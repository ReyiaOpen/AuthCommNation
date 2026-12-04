// The "Sign" control offered next to the text field a person is writing in.
//
// This control only *requests* a signature. The exact text is shown again, and must
// be approved, in a window owned by the extension. Nothing a web page does here can
// produce a signature on its own.

import type { SignRequestResponse, TabMessage } from './messages';
import { extractText, UI_ATTRIBUTE } from './dom-text';

const CSS_TEXT = `
:host { all: initial; position: fixed; z-index: 2147483647; display: none; pointer-events: none; }
.wrap > * { pointer-events: auto; }
:host([data-visible]) { display: block; }
.wrap { display: flex; align-items: center; gap: 8px; font: 500 12px/1.3 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; }
button {
  display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px 6px 9px; border-radius: 999px;
  border: 1px solid #0b5f38; background: #0b5f38; color: #ffffff; font: inherit; cursor: pointer;
  box-shadow: 0 2px 8px rgba(15, 23, 32, .25);
}
button:hover { background: #094d2e; }
button:focus-visible { outline: 2px solid #1a66d6; outline-offset: 2px; }
button[disabled] { opacity: .65; cursor: progress; }
svg { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
.status { max-width: 280px; padding: 5px 10px; border-radius: 8px; background: #1c2430; color: #ffffff; box-shadow: 0 2px 8px rgba(15, 23, 32, .25); }
.status:empty { display: none; }
`;

type Editable = HTMLTextAreaElement | HTMLElement;

/** The text field that would be signed for a focused element, if it is one worth offering. */
function editableFor(target: EventTarget | null): Editable | null {
  if (!(target instanceof HTMLElement) || target.closest(`[${UI_ATTRIBUTE}]`)) return null;
  let field: Editable | null = null;
  if (target instanceof HTMLTextAreaElement) {
    field = target.readOnly || target.disabled ? null : target;
  } else if (target.isContentEditable) {
    field = target;
    while (field.parentElement?.isContentEditable) field = field.parentElement;
  }
  // Skip tiny fields such as inline search boxes.
  return field && field.getBoundingClientRect().width >= 200 ? field : null;
}

function readEditable(field: Editable): string {
  return field instanceof HTMLTextAreaElement ? field.value : (extractText(field)?.text ?? '');
}

/** Appends the marker as its own paragraph, in a way page frameworks notice. */
function appendMarker(field: Editable, marker: string): void {
  if (field instanceof HTMLTextAreaElement) {
    const setValue = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')?.set;
    setValue?.call(field, `${field.value.replace(/\s+$/, '')}\n\n${marker}`);
    field.dispatchEvent(new Event('input', { bubbles: true }));
    return;
  }
  field.focus();
  const selection = getSelection();
  selection?.selectAllChildren(field);
  selection?.collapseToEnd();
  // execCommand is deprecated but remains the one insertion path that rich-text
  // editors reliably observe as user input.
  const inserted = document.execCommand('insertParagraph') && document.execCommand('insertText', false, marker);
  if (!inserted) {
    const line = document.createElement('div');
    line.textContent = marker;
    field.append(line);
    field.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: marker }));
  }
}

export function installComposer(): (message: TabMessage) => void {
  const host = document.createElement('div');
  host.setAttribute(UI_ATTRIBUTE, 'composer');
  const root = host.attachShadow({ mode: 'closed' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(CSS_TEXT);
  root.adoptedStyleSheets = [sheet];

  const wrap = document.createElement('div');
  wrap.className = 'wrap';
  const status = document.createElement('div');
  status.className = 'status';
  status.setAttribute('role', 'status');
  const button = document.createElement('button');
  button.type = 'button';
  button.title = 'Sign this text with your Civic Proof credential. You will be asked to approve the exact text.';
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', 'M8 1.8l5 1.9v3.8c0 3-2 5.4-5 6.7-3-1.3-5-3.7-5-6.7V3.7zM5.7 8l1.7 1.7 3-3.4');
  svg.append(path);
  const label = document.createElement('span');
  label.textContent = 'Sign';
  button.append(svg, label);
  wrap.append(status, button);
  root.append(wrap);
  document.documentElement.append(host);

  let field: Editable | null = null;
  let pending: { id: string; field: Editable } | null = null;
  let statusTimer: number | undefined;
  let hideTimer: number | undefined;

  const say = (text: string, clearAfter = 6000): void => {
    status.textContent = text;
    clearTimeout(statusTimer);
    if (text && clearAfter) statusTimer = window.setTimeout(() => (status.textContent = ''), clearAfter);
    place();
  };

  const place = (): void => {
    if (!field?.isConnected) {
      host.removeAttribute('data-visible');
      return;
    }
    host.setAttribute('data-visible', '');
    const rect = field.getBoundingClientRect();
    const own = wrap.getBoundingClientRect();
    // Inside the field's bottom-right corner, where it cannot cover the site's own
    // buttons. Fields too short for that get it just above their top-right corner.
    const inside = rect.height >= own.height + 40;
    const top = inside ? Math.min(rect.bottom, window.innerHeight) - own.height - 8 : rect.top - own.height - 6;
    host.style.top = `${Math.max(4, top)}px`;
    host.style.left = `${Math.max(4, Math.min(rect.right - own.width - 8, window.innerWidth - own.width - 4))}px`;
  };

  const requestSignature = async (): Promise<void> => {
    const target = field;
    if (!target || pending) return;
    const text = readEditable(target);
    if (!text.trim()) {
      say('Write something first.');
      return;
    }
    button.disabled = true;
    try {
      const response: SignRequestResponse | { error: string } = await chrome.runtime.sendMessage({ type: 'sign-request', text });
      if ('error' in response) say(response.error);
      else if (response.status === 'pending') {
        pending = { id: response.id, field: target };
        say('Approve the text in the Civic Proof window.', 0);
      } else if (response.status === 'needs-enrollment') say('You need a credential first. The enrollment page has been opened.');
      else say(response.message);
    } catch {
      say('Civic Proof was updated or disabled. Reload this page.');
    } finally {
      button.disabled = pending !== null;
    }
  };

  const finish = async (message: Extract<TabMessage, { type: 'sign-result' }>): Promise<void> => {
    const target = pending?.field;
    pending = null;
    button.disabled = false;
    if (!target?.isConnected) return;
    // The marker authenticates exactly the approved text. If the draft changed while
    // the approval window was open, adding the marker would only produce a mismatch.
    const { canonical } = (await chrome.runtime.sendMessage({ type: 'canonical-tail', text: readEditable(target) })) as { canonical: string };
    if (canonical !== message.canonical) {
      say('The text changed after you approved it, so no marker was added. Sign again.', 10000);
      return;
    }
    appendMarker(target, message.marker);
    say('Marker added. Post the message without changing it.');
  };

  // Keep the keyboard focus (and caret) in the text field when the control is clicked.
  button.addEventListener('mousedown', (event) => event.preventDefault());
  button.addEventListener('click', (event) => {
    // Ignore clicks synthesized by page scripts.
    if (event.isTrusted) void requestSignature();
  });

  document.addEventListener('focusin', (event) => {
    const next = editableFor(event.target);
    if (next) {
      clearTimeout(hideTimer);
      field = next;
      place();
    }
  });
  document.addEventListener('focusout', () => {
    clearTimeout(hideTimer);
    hideTimer = window.setTimeout(() => {
      if (!editableFor(document.activeElement) && !pending && !status.textContent) {
        field = null;
        place();
      }
    }, 200);
  });
  for (const type of ['scroll', 'resize', 'input'] as const) {
    window.addEventListener(type, () => requestAnimationFrame(place), { capture: true, passive: true });
  }

  // An already focused field (for example after the script is injected on demand).
  field = editableFor(document.activeElement);
  place();

  return (message: TabMessage): void => {
    if (message.type === 'sign-shortcut') {
      field = editableFor(document.activeElement) ?? field;
      place();
      void requestSignature();
    } else if (message.type === 'sign-result' && pending?.id === message.id) {
      void finish(message);
    } else if (message.type === 'sign-cancelled' && pending?.id === message.id) {
      pending = null;
      button.disabled = false;
      say(message.message ?? 'Signing cancelled. Nothing was signed.');
    }
  };
}
