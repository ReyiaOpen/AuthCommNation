// Enrollment page: obtains a credential from the issuer.
//
// The flow mirrors an OpenID Connect authorization-code flow with PKCE, which is what
// an integration with an authorized MitID broker would use: this page sends the person
// to the issuer, the issuer authenticates them through its broker and redirects back
// here with a one-time code, and the wallet (background service worker) exchanges the
// code for a credential using a blind issuance request.

import { ISSUER_URL } from './config';
import { ask, type CredentialSummary } from './messages';
import { $, b64url, errorMessage, randomToken } from './pages';

interface Enrollment {
  state: string;
  verifier: string;
}

function show(step: 'start' | 'working' | 'done' | 'error'): void {
  for (const section of document.querySelectorAll<HTMLElement>('main > section')) section.hidden = section.id !== `step-${step}`;
}

function fail(message: string): void {
  $('error-text').textContent = message;
  show('error');
}

async function start(): Promise<void> {
  const enrollment: Enrollment = { state: randomToken(24), verifier: randomToken(32) };
  await chrome.storage.session.set({ enrollment });
  const challenge = b64url(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(enrollment.verifier))));
  const url = new URL('/authorize', ISSUER_URL);
  url.searchParams.set('redirect_uri', chrome.runtime.getURL('enroll.html'));
  url.searchParams.set('state', enrollment.state);
  url.searchParams.set('code_challenge', challenge);
  location.assign(url);
}

async function complete(code: string, state: string): Promise<void> {
  show('working');
  // The code is single use: take it out of the address bar and history.
  history.replaceState(null, '', location.pathname);
  const { enrollment } = (await chrome.storage.session.get('enrollment')) as { enrollment?: Enrollment };
  await chrome.storage.session.remove('enrollment');
  if (!enrollment || enrollment.state !== state) {
    fail('This sign-in response does not belong to an enrollment started from this wallet. Nothing was issued.');
    return;
  }
  try {
    const credential = await ask<CredentialSummary>({ type: 'enroll', code, codeVerifier: enrollment.verifier });
    $('claim-label').textContent = credential.claimLabel;
    $('demo-tag').hidden = !credential.demo;
    $('issuer-name').textContent = credential.issuerName;
    $('validity').textContent = `${credential.validFrom} to ${credential.validUntil}`;
    show('done');
  } catch (error) {
    fail(errorMessage(error));
  }
}

$('start').addEventListener('click', () => void start().catch((error) => fail(errorMessage(error))));
$('retry').addEventListener('click', () => show('start'));
$('close').addEventListener('click', () => window.close());

const params = new URLSearchParams(location.search);
const code = params.get('code');
const state = params.get('state');
if (code && state) void complete(code, state);
else show('start');
