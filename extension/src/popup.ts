// Toolbar popup: wallet status, settings, signed-message history and a manual checker.

import { present } from './badge';
import { ask, type StateResponse, type TextVerification } from './messages';
import { $, errorMessage } from './pages';

const DEMO_ORIGINS = new Set(['http://localhost:8801', 'http://localhost:8802']);

function showError(error: unknown): void {
  $('error').textContent = errorMessage(error);
  $('error').hidden = false;
}

function openEnrollment(): void {
  void chrome.tabs.create({ url: chrome.runtime.getURL('enroll.html') });
  window.close();
}

async function render(): Promise<void> {
  const state = await ask<StateResponse>({ type: 'state' });
  const { credential } = state;
  $('credential-none').hidden = credential !== null;
  $('credential-some').hidden = credential === null;
  if (credential) {
    $('claim-label').textContent = credential.claimLabel;
    $('demo-tag').hidden = !credential.demo;
    $('issuer-name').textContent = credential.issuerName;
    $('valid-until').textContent = `${credential.validFrom} to ${credential.validUntil}`;
    $('expired').hidden = !credential.expired;
    const { pseudonymsUsed: used, pseudonymsMax: max } = credential;
    $('pseudonym').textContent = used && max ? `${used} of the ${max} allowed per calendar year` : 'one at a time';
    $('renews').textContent = credential.eligibleUntil ? `Renews by itself each month until ${credential.eligibleUntil}.` : '';
    const note = credential.startsOn
      ? `Your new pseudonym starts on ${credential.startsOn}. Until then this wallet cannot sign.`
      : credential.changeRequested
        ? 'A new pseudonym is requested. It starts with next month\'s credential; this month stays as it is.'
        : '';
    $('change-note').textContent = note;
    $('change-note').hidden = !note;
    // The year's pseudonyms are used up, unless the change would start in January.
    const noneLeft = used !== undefined && max !== undefined && used >= max && new Date().getUTCMonth() !== 11;
    $<HTMLButtonElement>('change').disabled = credential.changeRequested || Boolean(credential.startsOn) || noneLeft;
    $('renew').hidden = !credential.expired;
  }
  $<HTMLInputElement>('auto-verify').checked = state.settings.autoVerify;

  $('history-empty').hidden = state.history.length > 0;
  $('history').replaceChildren(
    ...state.history.map((entry) => {
      const item = document.createElement('li');
      const text = document.createElement('div');
      const preview = document.createElement('div');
      preview.className = 'preview';
      preview.textContent = entry.preview;
      const meta = document.createElement('div');
      meta.className = 'muted small';
      meta.textContent = `${entry.signedOn} · ${entry.host}`;
      text.append(preview, meta);
      const withdraw = document.createElement('button');
      withdraw.textContent = 'Withdraw';
      withdraw.title = 'Delete the proof. Copies of the message stay where they are, but its marker will no longer verify.';
      withdraw.addEventListener('click', async () => {
        withdraw.disabled = true;
        try {
          await ask({ type: 'withdraw', marker: entry.marker });
          await render();
        } catch (error) {
          withdraw.disabled = false;
          showError(error);
        }
      });
      item.append(text, withdraw);
      return item;
    }),
  );
}

async function renderSite(): Promise<void> {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab?.url || tab.id === undefined || !/^https?:/.test(tab.url)) return;
  const origin = new URL(tab.url).origin;
  const pattern = `${origin}/*`;
  const tabId = tab.id;
  $('site-card').hidden = false;
  const enabled = DEMO_ORIGINS.has(origin) || (await chrome.permissions.contains({ origins: [pattern] }));
  $('site-text').textContent = enabled
    ? `Civic Proof is on for ${new URL(origin).host}: it checks markers and offers signing in text fields.`
    : `Civic Proof is off for ${new URL(origin).host}. It cannot read or change this site until you turn it on.`;
  const button = $<HTMLButtonElement>('enable-site');
  button.hidden = enabled;
  button.onclick = async () => {
    try {
      // Must be requested directly from this click.
      if (!(await chrome.permissions.request({ origins: [pattern] }))) return;
      await ask({ type: 'enable-site', origin, tabId });
      await renderSite();
    } catch (error) {
      showError(error);
    }
  };
}

function renderManual(results: TextVerification[]): void {
  const container = $('manual-results');
  if (results.length === 0) {
    const p = document.createElement('p');
    p.className = 'result muted';
    p.textContent = 'No marker found in this text, so there is nothing to check.';
    container.replaceChildren(p);
    return;
  }
  container.replaceChildren(
    ...results.map(({ content, result }) => {
      const view = present({ kind: 'done', result });
      const block = document.createElement('div');
      block.className = 'result';
      const title = document.createElement('p');
      const strong = document.createElement('strong');
      strong.textContent = view.label;
      title.append(strong);
      if (result.demo_issuer && result.claim) {
        const tag = document.createElement('span');
        tag.className = 'tag';
        tag.textContent = 'DEMO';
        title.append(' ', tag);
      }
      const list = document.createElement('ul');
      list.className = 'small';
      for (const detail of view.details) {
        const item = document.createElement('li');
        item.textContent = detail.text.replace('The underlined text', 'The text below');
        list.append(item);
      }
      const quoted = document.createElement('div');
      quoted.className = 'signed-text small';
      quoted.textContent = content;
      block.append(title, list, quoted);
      return block;
    }),
  );
}

$('enroll').addEventListener('click', openEnrollment);
$('renew').addEventListener('click', openEnrollment);
$('change').addEventListener('click', async () => {
  // One pseudonym at a time: the change takes effect with next month's credential.
  await ask({ type: 'change-pseudonym' }).catch(showError);
  await render();
});
$('forget').addEventListener('click', async () => {
  await ask({ type: 'forget-credential' }).catch(showError);
  await render();
});
$<HTMLInputElement>('auto-verify').addEventListener('change', (event) => {
  void ask({ type: 'set-settings', settings: { autoVerify: (event.target as HTMLInputElement).checked } }).catch(showError);
});
$('manual-verify').addEventListener('click', async () => {
  try {
    renderManual(await ask<TextVerification[]>({ type: 'verify-text', text: $<HTMLTextAreaElement>('manual-text').value }));
  } catch (error) {
    showError(error);
  }
});

void render().catch(showError);
void renderSite().catch(() => {});
