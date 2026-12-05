// The verification badge shown next to a marker, and its details panel.
//
// Rendered in a closed shadow root so that page styles cannot restyle it and page
// scripts cannot read or rewrite its contents through the DOM. Status is never
// conveyed by colour alone: every state has its own icon and wording.

import type { Verification } from './messages';
import { UI_ATTRIBUTE } from './dom-text';

type Tone = 'ok' | 'bad' | 'warn' | 'neutral' | 'pending';

export type BadgeState = { kind: 'idle' } | { kind: 'pending' } | { kind: 'done'; result: Verification };

export interface Presentation {
  tone: Tone;
  label: string;
  /** Sentences explaining the outcome, most important first. */
  details: { icon?: 'check' | 'cross' | 'info'; text: string }[];
}

const ICONS: Record<Tone, string> = {
  ok: 'M3.5 8.5l3 3 6-7',
  bad: 'M4 4l8 8M12 4l-8 8',
  warn: 'M8 3.5v5.5M8 11.6v.4',
  neutral: 'M6 6.2a2 2 0 1 1 3.1 1.7c-.7.5-1.1.9-1.1 1.7M8 11.9v.2',
  pending: 'M4 8h.01M8 8h.01M12 8h.01',
};
const DETAIL_ICONS = { check: ICONS.ok, cross: ICONS.bad, info: 'M8 7.2v4M8 4.6v.3' };

function icon(path: string): SVGSVGElement {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('aria-hidden', 'true');
  const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  p.setAttribute('d', path);
  svg.append(p);
  return svg;
}

export function present(state: BadgeState): Presentation {
  if (state.kind === 'idle') {
    return { tone: 'neutral', label: 'Check proof', details: [{ icon: 'info', text: 'This message carries a Civic Proof marker. Select the badge to look up and check its proof.' }] };
  }
  if (state.kind === 'pending') return { tone: 'pending', label: 'Checking proof', details: [] };

  const r = state.result;
  const claim = r.claim_label ?? 'Credential';
  switch (r.status) {
    case 'verified':
      return {
        tone: 'ok',
        label: claim,
        details: [
          { icon: 'check', text: `Credential verified. ${r.claim_meaning ?? ''}`.trim() },
          { icon: 'check', text: 'Message integrity verified. The underlined text is exactly what was signed.' },
          { icon: 'info', text: 'Legal identity not disclosed by this proof.' },
          ...(r.reason === 'ok_historical'
            ? [{ icon: 'info' as const, text: `The credential expired on ${r.valid_until}. The proof was recorded on ${r.stored_on}, while it was still valid.` }]
            : []),
        ],
      };
    case 'invalid':
      if (r.reason === 'content_mismatch') {
        return {
          tone: 'bad',
          label: 'Does not match signed text',
          details: [
            { icon: 'cross', text: 'The text before this marker is not what was signed.' },
            { icon: 'info', text: 'It may have been edited after signing, or the marker may have been copied from a different message.' },
          ],
        };
      }
      return { tone: 'bad', label: 'Invalid proof', details: [{ icon: 'cross', text: 'The proof attached to this marker does not verify.' }] };
    case 'expired':
      return {
        tone: 'warn',
        label: 'Credential expired',
        details: [
          { icon: 'check', text: 'The text is exactly what was signed.' },
          { icon: 'info', text: `The signer's credential expired on ${r.valid_until}, and no record shows this proof existed before then.` },
        ],
      };
    case 'revoked':
      return { tone: 'bad', label: 'Issuer key revoked', details: [{ icon: 'cross', text: 'The issuer key behind this proof has been revoked, so the proof is not accepted.' }] };
    case 'unavailable': {
      const notFake = { icon: 'info' as const, text: 'This does not mean the message is fake. It only means nothing could be checked.' };
      switch (r.reason) {
        case 'proof_withdrawn':
          return { tone: 'neutral', label: 'Proof withdrawn', details: [{ icon: 'info', text: 'The signer withdrew the proof for this message.' }] };
        case 'proof_not_found':
          return { tone: 'neutral', label: 'No proof found', details: [{ icon: 'info', text: 'No proof is stored for this marker.' }, notFake] };
        case 'unknown_issuer':
          return { tone: 'neutral', label: 'Unknown issuer', details: [{ icon: 'info', text: 'The proof comes from an issuer this extension is not configured to trust.' }, notFake] };
        case 'unsupported':
          return { tone: 'neutral', label: 'Unsupported proof', details: [{ icon: 'info', text: 'The proof uses a version or claim this extension does not support yet.' }, notFake] };
        case 'resolver_unreachable':
          return { tone: 'neutral', label: 'Proof unavailable', details: [{ icon: 'info', text: 'The proof service could not be reached. Select the badge to try again.' }, notFake] };
        default:
          return { tone: 'neutral', label: 'Proof unavailable', details: [{ icon: 'info', text: 'The stored proof could not be read.' }, notFake] };
      }
    }
    default:
      return { tone: 'neutral', label: 'Not verified', details: [] };
  }
}

const CSS_TEXT = `
:host { all: initial; display: inline-block; vertical-align: baseline; margin: 0 0 0 .35em; }
* { box-sizing: border-box; }
.badge, .panel { font: 500 12px/1.3 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; letter-spacing: normal; text-transform: none; }
.badge {
  --fg: #44505c; --bg: #eef1f4; --bd: #c9d1d9;
  display: inline-flex; align-items: center; gap: 5px; max-width: 100%;
  padding: 3px 9px 3px 6px; border-radius: 999px; border: 1px solid var(--bd);
  background: var(--bg); color: var(--fg); cursor: pointer; white-space: nowrap;
}
.badge.ok { --fg: #0b5f38; --bg: #e3f4ea; --bd: #9fd4b5; }
.badge.bad { --fg: #9c1c13; --bg: #fdeceb; --bd: #f0aaa5; }
.badge.warn { --fg: #734700; --bg: #fff2d1; --bd: #e6c36e; }
.badge:hover { filter: brightness(.97); }
.badge:focus-visible, .close:focus-visible { outline: 2px solid #1a66d6; outline-offset: 2px; }
svg { width: 14px; height: 14px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
.label { overflow: hidden; text-overflow: ellipsis; }
.demo { font-size: 10px; font-weight: 700; letter-spacing: .04em; padding: 1px 5px; border-radius: 4px; background: var(--fg); color: var(--bg); }
.pending svg { animation: pulse 1s ease-in-out infinite; }
@keyframes pulse { 50% { opacity: .35; } }
@media (prefers-reduced-motion: reduce) { .pending svg { animation: none; } }

.panel {
  position: absolute; inset: auto; margin: 0; width: min(340px, calc(100vw - 16px)); max-height: min(440px, calc(100vh - 16px)); overflow: auto; scroll-margin: 8px;
  padding: 14px 16px; border-radius: 12px; border: 1px solid #c9d1d9; background: #ffffff; color: #1c2430;
  box-shadow: 0 8px 28px rgba(15, 23, 32, .22); font-weight: 400; font-size: 13px; line-height: 1.45; white-space: normal; text-align: left;
}
.panel h2 { margin: 0 24px 8px 0; font: 600 14px/1.3 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; text-wrap: balance; }
.panel ul { list-style: none; margin: 0; padding: 0; }
.panel li { display: flex; gap: 8px; margin: 6px 0; }
.panel li svg { margin-top: 2px; }
.panel li.check svg { color: #0b5f38; } .panel li.cross svg { color: #9c1c13; } .panel li.info svg { color: #5b6675; }
.note { margin: 10px 0 0; padding: 8px 10px; border-radius: 8px; background: #f3f5f7; color: #3a4552; }
.note.demo-note { background: #fff2d1; color: #5c3c00; }
.meta { margin: 10px 0 0; color: #5b6675; font-size: 12px; }
.close { position: absolute; top: 8px; right: 8px; width: 26px; height: 26px; display: grid; place-items: center; border: 0; border-radius: 6px; background: transparent; color: #5b6675; cursor: pointer; }
.close:hover { background: #eef1f4; }
@media (prefers-color-scheme: dark) {
  .badge { --fg: #c5ced8; --bg: #252d36; --bd: #3d4854; }
  .badge.ok { --fg: #8fe0b1; --bg: #133223; --bd: #26593e; }
  .badge.bad { --fg: #ffb3ac; --bg: #401512; --bd: #6e2a25; }
  .badge.warn { --fg: #f5d27a; --bg: #3a2c05; --bd: #66500f; }
  .badge:hover { filter: brightness(1.12); }
  .panel { background: #1b222a; color: #e6ebf0; border-color: #3d4854; box-shadow: 0 8px 28px rgba(0, 0, 0, .55); }
  .panel li.check svg { color: #8fe0b1; } .panel li.cross svg { color: #ffb3ac; } .panel li.info svg { color: #9aa6b4; }
  .note { background: #252d36; color: #c5ced8; } .note.demo-note { background: #3a2c05; color: #f5d27a; }
  .meta, .close { color: #9aa6b4; } .close:hover { background: #252d36; }
}
`;

let sheet: CSSStyleSheet | undefined;
function styles(): CSSStyleSheet {
  if (!sheet) {
    // A constructed stylesheet is not subject to the page's Content Security Policy.
    sheet = new CSSStyleSheet();
    sheet.replaceSync(CSS_TEXT);
  }
  return sheet;
}

export class Badge {
  readonly host: HTMLSpanElement;
  private readonly button: HTMLButtonElement;
  private readonly panel: HTMLDivElement;
  private state: BadgeState = { kind: 'idle' };

  /**
   * @param onActivate called when the person selects a badge that has nothing to
   *   show yet or whose check could not be completed (manual mode, or retry).
   * @param onHover called when the pointer or focus enters or leaves the badge.
   */
  constructor(onActivate: () => void, onHover: (inside: boolean) => void) {
    this.host = document.createElement('span');
    this.host.setAttribute(UI_ATTRIBUTE, 'badge');
    const root = this.host.attachShadow({ mode: 'closed' });
    root.adoptedStyleSheets = [styles()];

    this.button = document.createElement('button');
    this.button.type = 'button';
    this.button.setAttribute('aria-haspopup', 'dialog');
    this.panel = document.createElement('div');
    this.panel.className = 'panel';
    this.panel.setAttribute('role', 'dialog');
    this.panel.setAttribute('aria-label', 'Civic Proof verification details');
    this.panel.popover = 'auto';
    root.append(this.button, this.panel);

    this.button.addEventListener('click', (event) => {
      event.preventDefault();
      event.stopPropagation();
      const retry = this.state.kind === 'done' && this.state.result.reason === 'resolver_unreachable';
      if (this.state.kind === 'idle' || retry) onActivate();
      else if (this.state.kind === 'done') this.toggle();
    });
    for (const [type, inside] of [['pointerenter', true], ['pointerleave', false], ['focus', true], ['blur', false]] as const) {
      this.button.addEventListener(type, () => onHover(inside));
    }
    this.panel.addEventListener('toggle', () => this.button.setAttribute('aria-expanded', String(this.panel.matches(':popover-open'))));
    this.render();
  }

  set(state: BadgeState): void {
    this.state = state;
    if (this.panel.matches(':popover-open')) this.panel.hidePopover();
    this.render();
  }

  private toggle(): void {
    if (this.panel.matches(':popover-open')) {
      this.panel.hidePopover();
      return;
    }
    this.panel.showPopover();
    // The panel is positioned in page coordinates, directly under the badge, so it
    // scrolls with the message and never covers the signed text above it. Only when
    // the page ends right below the badge is it placed above instead.
    const anchor = this.button.getBoundingClientRect();
    const { width, height } = this.panel.getBoundingClientRect();
    const scroller = document.documentElement;
    const below = window.scrollY + anchor.bottom + 6;
    const fitsBelow = below + height + 8 <= Math.max(scroller.scrollHeight, window.innerHeight);
    const top = fitsBelow ? below : Math.max(window.scrollY + 8, window.scrollY + anchor.top - height - 6);
    const left = window.scrollX + Math.max(8, Math.min(anchor.left, scroller.clientWidth - width - 8));
    this.panel.style.left = `${left}px`;
    this.panel.style.top = `${top}px`;
    this.panel.scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
    this.panel.querySelector<HTMLButtonElement>('.close')?.focus({ preventScroll: true });
  }

  private render(): void {
    const view = present(this.state);
    const result = this.state.kind === 'done' ? this.state.result : undefined;
    const demo = result?.demo_issuer === true && result.claim !== undefined;

    // Mirrored on the host so the outcome is inspectable from outside the closed shadow root.
    this.host.dataset.status = result?.status ?? this.state.kind;
    this.host.dataset.reason = result?.reason ?? '';
    this.button.className = `badge ${view.tone}`;
    this.button.setAttribute('aria-expanded', 'false');
    this.button.setAttribute('aria-label', `Civic Proof: ${view.label}${demo ? ' (demo issuer)' : ''}. ${this.state.kind === 'done' ? 'Show details' : ''}`.trim());
    const label = document.createElement('span');
    label.className = 'label';
    label.textContent = view.label;
    this.button.replaceChildren(icon(ICONS[view.tone]), label);
    if (demo) {
      const tag = document.createElement('span');
      tag.className = 'demo';
      tag.textContent = 'DEMO';
      this.button.append(tag);
    }

    const heading = document.createElement('h2');
    heading.textContent = view.label;
    const close = document.createElement('button');
    close.type = 'button';
    close.className = 'close';
    close.setAttribute('aria-label', 'Close details');
    close.append(icon(ICONS.bad));
    close.addEventListener('click', () => {
      this.panel.hidePopover();
      this.button.focus();
    });
    const list = document.createElement('ul');
    for (const detail of view.details) {
      const item = document.createElement('li');
      item.className = detail.icon ?? 'info';
      const text = document.createElement('span');
      text.textContent = detail.text;
      item.append(icon(DETAIL_ICONS[detail.icon ?? 'info']), text);
      list.append(item);
    }
    this.panel.replaceChildren(close, heading, list);

    const note = (text: string, className = 'note'): void => {
      const p = document.createElement('p');
      p.className = className;
      p.textContent = text;
      this.panel.append(p);
    };
    if (demo) note('Demo issuer. This credential comes from a mock identity broker with fictional test identities. It proves nothing about a real person.', 'note demo-note');
    if (result?.status === 'verified') {
      note(`A holder of this credential authorized the original statement. That does not show who posted it here, that a person typed it, or that it is true. ${result.claim_not_implied ?? ''}`.trim());
    }
    const meta: string[] = [];
    if (result?.issuer_name && result.claim) meta.push(`Issuer: ${result.issuer_name}`);
    if (result?.signed_on && result.claim) meta.push(`Signing date stated by the signer: ${result.signed_on}`);
    if (result?.pseudonym && result.signed_on) {
      meta.push(`Pseudonym tag for ${result.signed_on}: ${result.pseudonym.slice(0, 12)}… Every message this pseudonym signs that day carries the same tag.`);
    }
    for (const warning of result?.warnings ?? []) meta.push(warning);
    for (const line of meta) note(line, 'meta');
  }
}
