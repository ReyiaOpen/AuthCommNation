// Background service worker: the wallet and the verifier.
//
// It is the only part of the extension that holds the credential, runs the
// cryptographic core (WebAssembly) and talks to the issuer and resolvers. Content
// scripts run inside web pages and are treated as untrusted: they can ask for a
// verification or *request* a signature, but a signature is only ever produced after
// the person approves the exact text in an extension-owned window that the page
// cannot script, cover or click.

import init, * as core from '../wasm/civic_proof.js';
import { ISSUER_URL, MAX_TEXT_LENGTH, RESOLVERS, TRUST_POLICY, TRUST_POLICY_JSON } from './config';
import type {
  CredentialSummary,
  HistoryEntry,
  LintWarning,
  PendingSignature,
  Request,
  Settings,
  SignRequestResponse,
  StateResponse,
  TabMessage,
  TextVerification,
  Verification,
  VerifyResponse,
} from './messages';

// ------------------------------------------------------------------ core

let coreReady: Promise<unknown> | undefined;
function ready(): Promise<unknown> {
  coreReady ??= init({ module_or_path: chrome.runtime.getURL('civic_proof_bg.wasm') });
  return coreReady;
}

const todayUtc = (): string => new Date().toISOString().slice(0, 10);

function b64urlEncode(bytes: Uint8Array): string {
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function b64urlDecode(text: string): Uint8Array<ArrayBuffer> {
  const binary = atob(text.replace(/-/g, '+').replace(/_/g, '/'));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function randomToken(bytes: number): string {
  return b64urlEncode(crypto.getRandomValues(new Uint8Array(bytes)));
}

async function sha256b64url(text: string): Promise<string> {
  return b64urlEncode(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))));
}

// --------------------------------------------------------------- storage

interface StoredCredential {
  issuer: string;
  kid: string;
  claim: string;
  valid_from: string;
  valid_until: string;
}

interface Pending {
  id: string;
  origin: string;
  text: string;
  canonical: string;
  lint: LintWarning[];
  tabId: number;
  frameId: number;
  windowId?: number;
}

const DEFAULT_SETTINGS: Settings = { autoVerify: true };
const MAX_HISTORY = 200;

/**
 * What the wallet holds. A credential is valid for one calendar month; the wallet
 * keeps the current one and, near the end of a month, the next.
 */
interface Wallet {
  /** Credentials as JSON, one per month, oldest first. */
  credentials: string[];
  /** Identifies this wallet to the issuer when it renews. */
  renewalToken?: string;
  /** Ask for a new pseudonym at the next renewal. */
  changePseudonym?: boolean;
  pseudonymsUsed?: number;
  pseudonymsMax?: number;
  eligibleUntil?: string;
}

interface Issued {
  response: unknown;
  renewal_token?: string;
  /** Set when a sign-in extended the enrollment instead of starting a new pseudonym. */
  extended?: boolean;
  pseudonyms_used: number;
  pseudonyms_max: number;
  eligible_until: string;
  message?: string;
}

async function getWallet(): Promise<Wallet> {
  const { wallet } = await chrome.storage.local.get('wallet');
  const stored = wallet as Partial<Wallet> | undefined;
  return { ...stored, credentials: Array.isArray(stored?.credentials) ? stored.credentials : [] };
}

const asCredential = (json: string): StoredCredential => JSON.parse(json) as StoredCredential;
const validOn = (wallet: Wallet, day: string): string | undefined =>
  wallet.credentials.find((json) => asCredential(json).valid_from <= day && day <= asCredential(json).valid_until);
const latestOf = (wallet: Wallet): string | undefined =>
  [...wallet.credentials].sort((a, b) => asCredential(a).valid_from.localeCompare(asCredential(b).valid_from)).at(-1);

async function issuerPost(path: string, body: unknown): Promise<Issued & { challenge?: string }> {
  let response: Response;
  try {
    response = await fetch(`${ISSUER_URL}${path}`, {
      method: 'POST',
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    });
  } catch {
    throw new Error('The issuer could not be reached.');
  }
  const answer = (await response.json().catch(() => ({}))) as Issued & { challenge?: string; error?: string };
  if (!response.ok) throw new IssuerRefusal(answer.error ?? 'refused', answer.message ?? 'The issuer refused the request.');
  return answer;
}

/** The issuer said no; `code` is its stable reason. */
class IssuerRefusal extends Error {
  constructor(readonly code: string, message: string) {
    super(message);
  }
}

let renewing: Promise<Wallet> | undefined;

/**
 * Fetches the wallet's next monthly credential. No sign-in is needed: the wallet
 * shows its renewal token and a proof made with its latest credential.
 */
function renew(): Promise<Wallet> {
  renewing ??= (async () => {
    const wallet = await getWallet();
    const latest = latestOf(wallet);
    if (!latest || !wallet.renewalToken) throw new Error('This wallet is not enrolled.');
    const { challenge } = await issuerPost('/renewal/challenge', { token: wallet.renewalToken });
    if (!challenge) throw new Error('The issuer answered unexpectedly.');
    const change = wallet.changePseudonym === true;
    // Continuing a pseudonym means committing to the same secret again; changing it, to a new one.
    const { request, state } = JSON.parse(change ? core.begin_issuance() : core.begin_renewal(latest)) as { request: unknown; state: unknown };
    let issued: Issued;
    try {
      issued = await issuerPost('/renewal', {
        token: wallet.renewalToken,
        challenge,
        proof: JSON.parse(core.renewal_proof(challenge, latest, TRUST_POLICY_JSON)),
        request,
        change_pseudonym: change,
      });
    } catch (error) {
      if (!(change && error instanceof IssuerRefusal && error.code === 'pseudonym_limit')) throw error;
      // No pseudonym left this year: drop the request and carry on with the current one.
      await chrome.storage.local.set({ wallet: { ...wallet, changePseudonym: false } });
      renewing = undefined;
      return renew();
    }
    const credential = core.finish_issuance(JSON.stringify(state), JSON.stringify(issued.response), TRUST_POLICY_JSON);
    const next: Wallet = {
      ...wallet,
      // A credential signs only inside its month, so older ones are of no further use.
      credentials: [...wallet.credentials, credential].slice(-3),
      changePseudonym: false,
      pseudonymsUsed: issued.pseudonyms_used,
      pseudonymsMax: issued.pseudonyms_max,
      eligibleUntil: issued.eligible_until,
    };
    await chrome.storage.local.set({ wallet: next });
    return next;
  })().finally(() => {
    renewing = undefined;
  });
  return renewing;
}

/** The credential to sign with today, renewing first if a new month has begun. */
async function getCredentialJson(): Promise<string | null> {
  const today = todayUtc();
  let wallet = await getWallet();
  let credential = validOn(wallet, today);
  const latest = latestOf(wallet);
  if (!credential && latest && asCredential(latest).valid_from <= today) {
    wallet = await renew().catch(() => wallet);
    credential = validOn(wallet, today);
  }
  // In the last week of a month, fetch the next month's credential ahead of time.
  const daysLeft = new Date(Date.UTC(Number(today.slice(0, 4)), Number(today.slice(5, 7)), 0)).getUTCDate() - Number(today.slice(8, 10));
  const nextMonth = new Date(Date.UTC(Number(today.slice(0, 4)), Number(today.slice(5, 7)), 1)).toISOString().slice(0, 10);
  if (credential && daysLeft < 7 && !validOn(wallet, nextMonth)) void renew().catch(() => {});
  return credential ?? null;
}

async function getSettings(): Promise<Settings> {
  const { settings } = await chrome.storage.local.get('settings');
  return { ...DEFAULT_SETTINGS, ...(settings as Partial<Settings> | undefined) };
}

async function getHistory(): Promise<HistoryEntry[]> {
  const { history } = await chrome.storage.local.get('history');
  return Array.isArray(history) ? (history as HistoryEntry[]) : [];
}

async function getPending(): Promise<Record<string, Pending>> {
  const { pending } = await chrome.storage.session.get('pending');
  return (pending as Record<string, Pending> | undefined) ?? {};
}

async function updatePending(change: (pending: Record<string, Pending>) => void): Promise<void> {
  const pending = await getPending();
  change(pending);
  await chrome.storage.session.set({ pending });
}

function summarize(credentialJson: string, wallet?: Wallet): CredentialSummary {
  const credential = JSON.parse(credentialJson) as StoredCredential;
  const today = todayUtc();
  const issuer = TRUST_POLICY.issuers.find((i) => i.id === credential.issuer);
  const claims = JSON.parse(core.claim_registry()) as { id: string; label: string }[];
  return {
    claim: credential.claim,
    claimLabel: claims.find((c) => c.id === credential.claim)?.label ?? credential.claim,
    issuerName: issuer?.name ?? credential.issuer,
    demo: issuer?.demo ?? false,
    validFrom: credential.valid_from,
    validUntil: credential.valid_until,
    // Past its month and past the enrollment period: only a new sign-in helps.
    expired: today > credential.valid_until && !(wallet?.renewalToken && wallet.eligibleUntil && today <= wallet.eligibleUntil),
    startsOn: credential.valid_from > today ? credential.valid_from : undefined,
    pseudonymsUsed: wallet?.pseudonymsUsed,
    pseudonymsMax: wallet?.pseudonymsMax,
    eligibleUntil: wallet?.eligibleUntil,
    changeRequested: wallet?.changePseudonym === true,
  };
}

// ------------------------------------------------------------- resolvers

type Lookup = { state: 'found'; sealed: string; storedOn?: string } | { state: 'not_found' | 'withdrawn' | 'unreachable' };

// Proofs are immutable once published, but their signer may withdraw them, so found
// proofs are reused only for a while. Negative answers are cached briefly; failures
// are not cached.
const lookupCache = new Map<string, { lookup: Lookup; expires: number }>();
const FOUND_TTL = 10 * 60_000;
const MISSING_TTL = 30_000;

async function lookupSealed(lookupId: string): Promise<Lookup> {
  const cached = lookupCache.get(lookupId);
  if (cached && cached.expires > Date.now()) return cached.lookup;

  let reachable = false;
  let withdrawn = false;
  for (const resolver of RESOLVERS) {
    try {
      // No cookies, no referrer: the resolver learns the lookup identifier and nothing
      // about the page it appeared on.
      const response = await fetch(`${resolver}/v1/proofs/${lookupId}`, { credentials: 'omit', referrerPolicy: 'no-referrer' });
      if (response.status === 200) {
        const sealed = b64urlEncode(new Uint8Array(await response.arrayBuffer()));
        const lookup: Lookup = { state: 'found', sealed, storedOn: storageDay(response, lookupId, sealed) };
        lookupCache.set(lookupId, { lookup, expires: Date.now() + FOUND_TTL });
        return lookup;
      }
      reachable ||= response.status === 404 || response.status === 410;
      withdrawn ||= response.status === 410;
    } catch {
      // Try the next resolver.
    }
  }
  if (!reachable) return { state: 'unreachable' };
  const lookup: Lookup = { state: withdrawn ? 'withdrawn' : 'not_found' };
  lookupCache.set(lookupId, { lookup, expires: Date.now() + MISSING_TTL });
  return lookup;
}

/**
 * The day a proof is shown to have been stored. With monthly credentials this is
 * what most verifications rest on, so it comes from the resolver's signed receipt
 * whenever the trust policy names receipt keys, and from the plain header only if
 * it names none.
 */
function storageDay(response: Response, lookupId: string, sealed: string): string | undefined {
  const receiptKeys = (TRUST_POLICY as { receipt_keys?: unknown[] }).receipt_keys ?? [];
  if (receiptKeys.length) {
    const header = response.headers.get('x-receipt');
    if (!header) return undefined;
    try {
      return core.receipt_date(new TextDecoder().decode(b64urlDecode(header)), lookupId, sealed, TRUST_POLICY_JSON) ?? undefined;
    } catch {
      return undefined;
    }
  }
  const plain = response.headers.get('x-stored-on') ?? '';
  return /^\d{4}-\d{2}-\d{2}$/.test(plain) ? plain : undefined;
}

function verifyWith(content: string, marker: string, lookup: Lookup): Verification {
  const sealed = lookup.state === 'found' ? lookup.sealed : undefined;
  const storedOn = lookup.state === 'found' ? lookup.storedOn : undefined;
  return JSON.parse(core.verify(content, marker, lookup.state, sealed, TRUST_POLICY_JSON, todayUtc(), storedOn, undefined)) as Verification;
}

/** Verifies a marker against several possible extents of the surrounding text. */
async function verifyCandidates(marker: string, candidates: string[]): Promise<VerifyResponse> {
  await ready();
  const lookup = await lookupSealed(core.lookup_id(marker));
  let mismatch: Verification | undefined;
  for (const [index, candidate] of candidates.slice(0, 12).entries()) {
    if (candidate.length > MAX_TEXT_LENGTH) continue;
    const result = verifyWith(candidate, marker, lookup);
    // Any outcome other than "this text is not what was signed" does not depend on
    // which candidate was tried.
    if (result.reason !== 'content_mismatch') return { result, matched: result.integrity ? index : -1 };
    mismatch = result;
  }
  return { result: mismatch ?? verifyWith('', marker, lookup), matched: -1 };
}

async function verifyText(text: string): Promise<TextVerification[]> {
  await ready();
  const segments = JSON.parse(core.signed_segments(text)) as { marker: string; lookup_id: string; content: string }[];
  const results: TextVerification[] = [];
  for (const segment of segments) {
    const lookup = await lookupSealed(segment.lookup_id);
    results.push({ marker: segment.marker, content: core.canonicalize(segment.content), result: verifyWith(segment.content, segment.marker, lookup) });
  }
  return results;
}

// ---------------------------------------------------------------- signing

function tellTab(pending: Pick<Pending, 'tabId' | 'frameId'>, message: TabMessage): void {
  chrome.tabs.sendMessage(pending.tabId, message, { frameId: pending.frameId }).catch(() => {
    // The tab was closed or navigated away; nothing to deliver.
  });
}

async function requestSignature(text: string, sender: chrome.runtime.MessageSender): Promise<SignRequestResponse> {
  if (sender.tab?.id === undefined || !sender.url) return { status: 'error', message: 'Signing can only be requested from a tab.' };
  const credentialJson = await getCredentialJson();
  if (!credentialJson) {
    const wallet = await getWallet();
    const latest = latestOf(wallet);
    if (latest && asCredential(latest).valid_from > todayUtc()) {
      return { status: 'error', message: `Your new pseudonym starts on ${asCredential(latest).valid_from}. Until then this wallet cannot sign.` };
    }
    await chrome.tabs.create({ url: chrome.runtime.getURL('enroll.html') });
    return { status: 'needs-enrollment' };
  }
  if (text.length > MAX_TEXT_LENGTH) return { status: 'error', message: 'This text is too long to sign.' };
  // Only the text after an existing marker is new; earlier signed statements keep
  // their own markers.
  const tail = core.unsigned_tail(text);
  const canonical = core.canonicalize(tail);
  if (!canonical) return { status: 'error', message: 'There is no new text to sign.' };

  const pending: Pending = {
    id: crypto.randomUUID(),
    origin: new URL(sender.url).origin,
    text: tail,
    canonical,
    lint: JSON.parse(core.lint_text(tail)) as LintWarning[],
    tabId: sender.tab.id,
    frameId: sender.frameId ?? 0,
  };
  // One open approval per tab: a newer request replaces the older one.
  const existing = await getPending();
  for (const other of Object.values(existing)) {
    if (other.tabId === pending.tabId) await cancelPending(other.id);
  }
  const approval = await chrome.windows.create({
    url: chrome.runtime.getURL(`approve.html?id=${pending.id}`),
    type: 'popup',
    width: 480,
    height: 680,
    focused: true,
  });
  pending.windowId = approval?.id;
  await updatePending((all) => {
    all[pending.id] = pending;
  });
  return { status: 'pending', id: pending.id };
}

async function cancelPending(id: string, message?: string): Promise<void> {
  const pending = (await getPending())[id];
  if (!pending) return;
  await updatePending((all) => {
    delete all[id];
  });
  tellTab(pending, { type: 'sign-cancelled', id, message });
  if (pending.windowId !== undefined) chrome.windows.remove(pending.windowId).catch(() => {});
}

async function describePending(id: string): Promise<PendingSignature> {
  const pending = (await getPending())[id];
  const credentialJson = await getCredentialJson();
  if (!pending || !credentialJson) throw new Error('This signing request is no longer open.');
  return { id, origin: pending.origin, canonical: pending.canonical, lint: pending.lint, credential: summarize(credentialJson, await getWallet()) };
}

async function approvePending(id: string): Promise<void> {
  const pending = (await getPending())[id];
  const credentialJson = await getCredentialJson();
  if (!pending || !credentialJson) throw new Error('This signing request is no longer open.');

  const today = todayUtc();
  const auth = JSON.parse(core.authorize(pending.text, credentialJson, TRUST_POLICY_JSON, today, undefined)) as {
    marker: string;
    lookup_id: string;
    sealed: string;
    canonical_text: string;
  };

  // Publish the sealed proof before the marker is handed to the page, so a marker
  // never exists without its proof.
  const deleteToken = randomToken(24);
  const deleteTokenHash = await sha256b64url(deleteToken);
  let published = false;
  for (const resolver of RESOLVERS) {
    try {
      const response = await fetch(`${resolver}/v1/proofs/${auth.lookup_id}`, {
        method: 'PUT',
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
        headers: { 'content-type': 'application/octet-stream', 'x-delete-token-hash': deleteTokenHash },
        body: b64urlDecode(auth.sealed),
      });
      if (response.status === 201) {
        published = true;
        break;
      }
    } catch {
      // Try the next resolver.
    }
  }
  if (!published) throw new Error('The proof could not be published to a resolver, so nothing was signed. Check your connection and try again.');

  lookupCache.set(auth.lookup_id, { lookup: { state: 'found', sealed: auth.sealed, storedOn: today }, expires: Date.now() + FOUND_TTL });
  const entry: HistoryEntry = {
    marker: auth.marker,
    deleteToken,
    signedOn: today,
    host: new URL(pending.origin).host,
    preview: auth.canonical_text.length > 80 ? `${auth.canonical_text.slice(0, 79)}…` : auth.canonical_text,
  };
  await chrome.storage.local.set({ history: [entry, ...(await getHistory())].slice(0, MAX_HISTORY) });
  await updatePending((all) => {
    delete all[id];
  });
  tellTab(pending, { type: 'sign-result', id, marker: auth.marker, canonical: auth.canonical_text });
}

async function withdraw(marker: string): Promise<void> {
  const history = await getHistory();
  const entry = history.find((h) => h.marker === marker);
  if (!entry) throw new Error('This wallet did not publish that marker.');
  const lookupId = core.lookup_id(marker);
  let done = false;
  for (const resolver of RESOLVERS) {
    try {
      const response = await fetch(`${resolver}/v1/proofs/${lookupId}`, {
        method: 'DELETE',
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
        headers: { 'x-delete-token': entry.deleteToken },
      });
      done ||= response.status === 204 || response.status === 404;
      // Replace this browser's cached copy of the proof with the resolver's new answer.
      await fetch(`${resolver}/v1/proofs/${lookupId}`, { cache: 'reload', credentials: 'omit', referrerPolicy: 'no-referrer' });
    } catch {
      // Try the next resolver.
    }
  }
  if (!done) throw new Error('The resolver could not be reached. The proof was not withdrawn.');
  lookupCache.delete(lookupId);
  await chrome.storage.local.set({ history: history.filter((h) => h.marker !== marker) });
}

// ------------------------------------------------------------- enrollment

async function enroll(code: string, codeVerifier: string): Promise<CredentialSummary> {
  const { request, state } = JSON.parse(core.begin_issuance()) as { request: unknown; state: unknown };
  const held = await getWallet();
  // A wallet that already holds a pseudonym shows its token, so that the sign-in
  // extends the enrollment and the pseudonym carries on.
  const renewalToken = held.credentials.length > 0 ? held.renewalToken : undefined;
  const issued = await issuerPost('/credential', { code, code_verifier: codeVerifier, request, ...(renewalToken ? { renewal_token: renewalToken } : {}) });
  if (issued.extended) {
    const extended: Wallet = { ...held, pseudonymsUsed: issued.pseudonyms_used, pseudonymsMax: issued.pseudonyms_max, eligibleUntil: issued.eligible_until };
    await chrome.storage.local.set({ wallet: extended });
    // Fetch this month's credential now if the old enrollment had run out.
    const current = (await getCredentialJson()) ?? latestOf(await getWallet());
    if (!current) throw new Error('The wallet holds no credential.');
    return summarize(current, await getWallet());
  }
  // Verifies the issuer's signature against the bundled trust policy before storing.
  const credentialJson = core.finish_issuance(JSON.stringify(state), JSON.stringify(issued.response), TRUST_POLICY_JSON);
  // This sign-in started a new pseudonym; credentials of the previous one are dropped.
  const wallet: Wallet = {
    credentials: [credentialJson],
    renewalToken: issued.renewal_token,
    changePseudonym: false,
    pseudonymsUsed: issued.pseudonyms_used,
    pseudonymsMax: issued.pseudonyms_max,
    eligibleUntil: issued.eligible_until,
  };
  await chrome.storage.local.set({ wallet });
  return summarize(credentialJson, wallet);
}

/** Notes that the user wants a new pseudonym and fetches next month's credential for it if possible. */
async function changePseudonym(): Promise<void> {
  const wallet = await getWallet();
  await chrome.storage.local.set({ wallet: { ...wallet, changePseudonym: true } });
  // If next month's credential was already fetched, the change applies a month later.
  await renew().catch(() => {});
}

// ---------------------------------------------------- per-site activation

async function enableSite(origin: string, tabId: number): Promise<void> {
  const pattern = `${new URL(origin).origin}/*`;
  if (!(await chrome.permissions.contains({ origins: [pattern] }))) throw new Error('Permission for this site was not granted.');
  const id = `site:${new URL(origin).host}`;
  const registered = await chrome.scripting.getRegisteredContentScripts({ ids: [id] });
  if (registered.length === 0) {
    await chrome.scripting.registerContentScripts([{ id, matches: [pattern], js: ['content.js'], runAt: 'document_idle', persistAcrossSessions: true }]);
  }
  await chrome.scripting.executeScript({ target: { tabId }, files: ['content.js'] });
}

// --------------------------------------------------------------- routing

const extensionOrigin = new URL(chrome.runtime.getURL('')).origin;

/** True if the message comes from one of this extension's own pages. */
function fromExtensionPage(sender: chrome.runtime.MessageSender): boolean {
  return sender.id === chrome.runtime.id && typeof sender.url === 'string' && new URL(sender.url).origin === extensionOrigin;
}

async function handle(request: Request, sender: chrome.runtime.MessageSender): Promise<unknown> {
  await ready();

  // Requests a web page's content script may make.
  switch (request.type) {
    case 'sign-request':
      return requestSignature(String(request.text), sender);
    case 'canonical-tail':
      return { canonical: core.canonicalize(core.unsigned_tail(String(request.text).slice(0, MAX_TEXT_LENGTH))) };
    case 'verify':
      return verifyCandidates(String(request.marker), request.candidates.map(String));
    case 'get-settings':
      return getSettings();
  }

  // Everything else touches the wallet and is reserved for the extension's own pages.
  if (!fromExtensionPage(sender)) throw new Error('Not allowed from this context.');
  switch (request.type) {
    case 'state': {
      await getCredentialJson(); // renews first if a new month has begun
      const wallet = await getWallet();
      const shown = validOn(wallet, todayUtc()) ?? latestOf(wallet);
      const state: StateResponse = { credential: shown ? summarize(shown, wallet) : null, history: await getHistory(), settings: await getSettings() };
      return state;
    }
    case 'set-settings': {
      const settings: Settings = { autoVerify: Boolean(request.settings.autoVerify) };
      await chrome.storage.local.set({ settings });
      for (const tab of await chrome.tabs.query({})) {
        if (tab.id !== undefined) chrome.tabs.sendMessage(tab.id, { type: 'settings-changed', settings } satisfies TabMessage).catch(() => {});
      }
      return settings;
    }
    case 'sign-pending':
      return describePending(request.id);
    case 'sign-decision':
      if (request.approve) await approvePending(request.id);
      else await cancelPending(request.id);
      return { ok: true };
    case 'enroll':
      return enroll(request.code, request.codeVerifier);
    case 'withdraw':
      await withdraw(request.marker);
      return { ok: true };
    case 'forget-credential':
      await chrome.storage.local.remove('wallet');
      return { ok: true };
    case 'change-pseudonym':
      await changePseudonym();
      return { ok: true };
    case 'verify-text':
      return verifyText(String(request.text).slice(0, MAX_TEXT_LENGTH * 4));
    case 'enable-site':
      await enableSite(request.origin, request.tabId);
      return { ok: true };
  }
}

chrome.runtime.onMessage.addListener((request: Request, sender, sendResponse) => {
  handle(request, sender).then(sendResponse, (error: unknown) => {
    sendResponse({ error: error instanceof Error ? error.message : String(error) });
  });
  return true; // respond asynchronously
});

// Closing the approval window is a refusal.
chrome.windows.onRemoved.addListener((windowId) => {
  void getPending().then((all) => {
    for (const pending of Object.values(all)) {
      if (pending.windowId === windowId) void cancelPending(pending.id);
    }
  });
});

// Keyboard shortcut: request a signature for the focused text field.
chrome.commands.onCommand.addListener((command, tab) => {
  if (command === 'sign-focused' && tab?.id !== undefined) {
    chrome.tabs.sendMessage(tab.id, { type: 'sign-shortcut' } satisfies TabMessage).catch(() => {});
  }
});
