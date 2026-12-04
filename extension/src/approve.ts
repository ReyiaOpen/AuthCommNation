// Approval window: the only place where a signature can be authorized.
//
// It is an extension page in its own window, so the requesting web page can neither
// read nor script nor cover it. It shows the exact canonical text that will be signed
// and what the resulting proof will and will not reveal.

import { ask, type PendingSignature } from './messages';
import { $, errorMessage } from './pages';

const id = new URLSearchParams(location.search).get('id') ?? '';
const approve = $<HTMLButtonElement>('approve');
const cancel = $<HTMLButtonElement>('cancel');

function closed(): void {
  $('content').hidden = true;
  $('closed').hidden = false;
  approve.hidden = true;
  cancel.textContent = 'Close';
}

async function load(): Promise<void> {
  let pending: PendingSignature;
  try {
    pending = await ask<PendingSignature>({ type: 'sign-pending', id });
  } catch {
    closed();
    return;
  }
  $('origin').textContent = pending.origin;
  $('text').textContent = pending.canonical;
  $('claim-label').textContent = pending.credential.claimLabel;
  $('demo-tag').hidden = !pending.credential.demo;
  if (pending.lint.length > 0) {
    $('lint-list').replaceChildren(
      ...pending.lint.map((warning) => {
        const item = document.createElement('li');
        item.textContent = warning.message;
        return item;
      }),
    );
    $('lint').hidden = false;
  }
  $('content').hidden = false;
  // A short delay keeps a stray click or key press meant for the page underneath
  // from approving the signature the moment the window appears.
  setTimeout(() => (approve.disabled = false), 600);
}

approve.addEventListener('click', async () => {
  approve.disabled = true;
  cancel.disabled = true;
  approve.textContent = 'Signing…';
  try {
    await ask({ type: 'sign-decision', id, approve: true });
    window.close();
  } catch (error) {
    $('error').textContent = errorMessage(error);
    $('error').hidden = false;
    approve.textContent = 'Sign and add marker';
    approve.disabled = false;
    cancel.disabled = false;
  }
});

cancel.addEventListener('click', async () => {
  await ask({ type: 'sign-decision', id, approve: false }).catch(() => {});
  window.close();
});

void load();
