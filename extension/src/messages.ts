// Messages exchanged between the content script, extension pages and the background
// service worker. The service worker is the only component that holds the credential
// and runs the cryptographic core.

/** Result of verifying one piece of content (mirrors civic-proof-core's `Verification`). */
export interface Verification {
  status: 'verified' | 'invalid' | 'expired' | 'revoked' | 'unavailable' | 'unverified';
  reason: string;
  integrity: boolean;
  claim?: string;
  claim_label?: string;
  claim_meaning?: string;
  claim_not_implied?: string;
  jurisdiction?: string;
  issuer?: string;
  issuer_name?: string;
  demo_issuer: boolean;
  signed_on?: string;
  valid_until?: string;
  stored_on?: string;
  /** Tag shared by every message the same pseudonym signed on `signed_on`. */
  pseudonym?: string;
  warnings: string[];
}

export interface LintWarning {
  code: string;
  message: string;
  count: number;
}

export interface CredentialSummary {
  claim: string;
  claimLabel: string;
  issuerName: string;
  demo: boolean;
  validFrom: string;
  validUntil: string;
  /** True if the wallet cannot sign today and cannot renew by itself: sign in again. */
  expired: boolean;
  /** Set if the pseudonym has not started yet: the day it does. */
  startsOn?: string;
  /** Pseudonyms started this calendar year, and how many a person may start. */
  pseudonymsUsed?: number;
  pseudonymsMax?: number;
  /** The wallet renews by itself each month until this day. */
  eligibleUntil?: string;
  /** A new pseudonym was asked for and starts with the next monthly credential. */
  changeRequested: boolean;
}

export interface HistoryEntry {
  marker: string;
  deleteToken: string;
  signedOn: string;
  host: string;
  preview: string;
}

export interface Settings {
  /** Look up and verify markers as pages are read. When off, markers are verified on click. */
  autoVerify: boolean;
}

export interface PendingSignature {
  id: string;
  origin: string;
  /** The exact canonical text that will be signed. */
  canonical: string;
  lint: LintWarning[];
  credential: CredentialSummary;
}

/** Requests a content script may send. */
export type ContentRequest =
  | { type: 'sign-request'; text: string }
  | { type: 'canonical-tail'; text: string }
  | { type: 'verify'; marker: string; candidates: string[] }
  | { type: 'get-settings' };

/** Requests only extension pages may send. */
export type PageRequest =
  | { type: 'state' }
  | { type: 'set-settings'; settings: Settings }
  | { type: 'sign-pending'; id: string }
  | { type: 'sign-decision'; id: string; approve: boolean }
  | { type: 'enroll'; code: string; codeVerifier: string }
  | { type: 'withdraw'; marker: string }
  | { type: 'forget-credential' }
  | { type: 'change-pseudonym' }
  | { type: 'verify-text'; text: string }
  | { type: 'enable-site'; origin: string; tabId: number };

export type Request = ContentRequest | PageRequest;

export interface StateResponse {
  credential: CredentialSummary | null;
  history: HistoryEntry[];
  settings: Settings;
}

export type SignRequestResponse =
  | { status: 'pending'; id: string }
  | { status: 'needs-enrollment' }
  | { status: 'error'; message: string };

export interface VerifyResponse {
  result: Verification;
  /** Index of the candidate the result refers to, or -1 if none matched. */
  matched: number;
}

export interface TextVerification {
  marker: string;
  content: string;
  result: Verification;
}

/** Messages the background sends to a content script. */
export type TabMessage =
  | { type: 'sign-result'; id: string; marker: string; canonical: string }
  | { type: 'sign-cancelled'; id: string; message?: string }
  | { type: 'sign-shortcut' }
  | { type: 'settings-changed'; settings: Settings };

export type Failure = { error: string };

export function isFailure(value: unknown): value is Failure {
  return typeof value === 'object' && value !== null && typeof (value as Failure).error === 'string';
}

/** Sends a request to the background service worker and unwraps failures. */
export async function ask<T>(request: Request): Promise<T> {
  const response: unknown = await chrome.runtime.sendMessage(request);
  if (isFailure(response)) throw new Error(response.error);
  return response as T;
}
