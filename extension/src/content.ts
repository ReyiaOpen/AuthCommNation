// Content script: finds markers in the page, shows their verification result, and
// offers signing in text fields.
//
// It runs inside web pages and is therefore treated as untrusted by the background
// service worker. It never sees the credential and cannot create signatures.

import { Badge } from './badge';
import { installComposer } from './compose';
import { MAX_TEXT_LENGTH } from './config';
import { extractText, MARKER_PATTERN, UI_ATTRIBUTE, type DomPosition } from './dom-text';
import type { Settings, TabMessage, VerifyResponse } from './messages';

interface Candidate {
  text: string;
  start: DomPosition | null;
  end: DomPosition | null;
}

interface MarkerRecord {
  node: Text;
  marker: string;
  index: number;
  badge: Badge;
  markerRange: Range;
  contentRange: Range | null;
  /** Fingerprint of the candidate texts last sent for verification. */
  fingerprint: string | null;
  request: number;
}

const MAX_ANCESTORS = 8;
const HIGHLIGHT_CSS = `
::highlight(civic-proof-marker) { color: GrayText; }
::highlight(civic-proof-signed) { text-decoration: underline; text-decoration-color: #2f9e6a; text-decoration-thickness: 2px; text-underline-offset: 3px; }
::highlight(civic-proof-focus) { background-color: rgba(47, 158, 106, .22); }
`;

function main(): void {
  let settings: Settings = { autoVerify: true };
  const records: MarkerRecord[] = [];

  // The CSS Custom Highlight API styles text ranges without changing the page's DOM,
  // so the site's own scripts never see foreign elements inside their text.
  const highlights = {
    marker: new Highlight(),
    signed: new Highlight(),
    focus: new Highlight(),
  };
  CSS.highlights.set('civic-proof-marker', highlights.marker);
  CSS.highlights.set('civic-proof-signed', highlights.signed);
  CSS.highlights.set('civic-proof-focus', highlights.focus);
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(HIGHLIGHT_CSS);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];

  /** Possible extents of the statement ending at a marker, innermost first. */
  function candidatesFor(node: Text, index: number): Candidate[] {
    const candidates: Candidate[] = [];
    const seen = new Set<string>();
    let element = node.parentElement;
    for (let depth = 0; element && depth < MAX_ANCESTORS && element !== document.documentElement; depth++) {
      const extracted = extractText(element, { node, offset: index });
      if (!extracted) break; // larger ancestors would be too large as well
      if (extracted.text.trim() && extracted.text.length <= MAX_TEXT_LENGTH && !seen.has(extracted.text)) {
        seen.add(extracted.text);
        candidates.push(extracted);
      }
      if (element === document.body) break;
      element = element.parentElement;
    }
    return candidates;
  }

  function setContentRange(record: MarkerRecord, candidate: Candidate | null): void {
    if (record.contentRange) {
      highlights.signed.delete(record.contentRange);
      highlights.focus.delete(record.contentRange);
      record.contentRange = null;
    }
    const { start, end } = candidate ?? {};
    if (!start?.node.isConnected || !end?.node.isConnected) return;
    const range = new Range();
    try {
      range.setStart(start.node, Math.min(start.offset, start.node.data.length));
      range.setEnd(end.node, Math.min(end.offset, end.node.data.length));
    } catch {
      return;
    }
    record.contentRange = range;
    highlights.signed.add(range);
  }

  async function verify(record: MarkerRecord, candidates: Candidate[]): Promise<void> {
    const request = ++record.request;
    record.badge.set({ kind: 'pending' });
    setContentRange(record, null);
    let response: VerifyResponse | { error: string };
    try {
      response = await chrome.runtime.sendMessage({ type: 'verify', marker: record.marker, candidates: candidates.map((c) => c.text) });
    } catch {
      return; // the extension was reloaded; this page's script is orphaned
    }
    if (request !== record.request || !record.node.isConnected) return;
    if ('error' in response) {
      record.badge.set({ kind: 'idle' });
      return;
    }
    record.badge.set({ kind: 'done', result: response.result });
    // Show exactly which text the proof covers, and nothing more.
    if (response.result.integrity) setContentRange(record, candidates[response.matched] ?? null);
  }

  function dispose(record: MarkerRecord): void {
    record.request++;
    record.badge.host.remove();
    highlights.marker.delete(record.markerRange);
    setContentRange(record, null);
  }

  function inEditableOrOwnUi(node: Text): boolean {
    const parent = node.parentElement;
    return !parent || parent.isContentEditable || parent.closest(`[${UI_ATTRIBUTE}], textarea, script, style, noscript`) !== null;
  }

  function scan(): void {
    // Drop records whose marker left the page or changed.
    for (let i = records.length - 1; i >= 0; i--) {
      const record = records[i]!;
      if (!record.node.isConnected || !record.node.data.startsWith(record.marker, record.index) || inEditableOrOwnUi(record.node)) {
        dispose(record);
        records.splice(i, 1);
      }
    }

    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, {
      acceptNode: (node) => ((node as Text).data.includes('[cp1:') ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT),
    });
    const found: { node: Text; marker: string; index: number }[] = [];
    for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
      if (inEditableOrOwnUi(node)) continue;
      for (const match of node.data.matchAll(MARKER_PATTERN)) found.push({ node, marker: match[0], index: match.index });
    }

    for (const { node, marker, index } of found) {
      let record = records.find((r) => r.node === node && r.index === index && r.marker === marker);
      if (!record) {
        const markerRange = new Range();
        markerRange.setStart(node, index);
        markerRange.setEnd(node, index + marker.length);
        highlights.marker.add(markerRange);
        const created: MarkerRecord = {
          node,
          marker,
          index,
          markerRange,
          contentRange: null,
          fingerprint: null,
          request: 0,
          badge: new Badge(
            () => void verify(created, candidatesFor(created.node, created.index)),
            (inside) => {
              if (!created.contentRange) return;
              if (inside) highlights.focus.add(created.contentRange);
              else highlights.focus.delete(created.contentRange);
            },
          ),
        };
        record = created;
        records.push(record);
      }
      // (Re)attach the badge right after the text that holds the marker.
      if (record.badge.host.previousSibling !== node) node.after(record.badge.host);

      if (!settings.autoVerify) continue;
      // Verify when first seen, and again whenever the surrounding text changes.
      const candidates = candidatesFor(node, index);
      const fingerprint = candidates.map((c) => c.text).join('\u0000');
      if (fingerprint !== record.fingerprint) {
        record.fingerprint = fingerprint;
        void verify(record, candidates);
      }
    }
  }

  let scanTimer: number | undefined;
  const scheduleScan = (): void => {
    clearTimeout(scanTimer);
    scanTimer = window.setTimeout(scan, 250);
  };

  const isOwnNode = (node: Node): boolean => node instanceof Element && node.hasAttribute(UI_ATTRIBUTE);
  new MutationObserver((mutations) => {
    // Ignore the changes this script makes itself.
    const relevant = mutations.some(
      (m) => m.type === 'characterData' || ![...m.addedNodes, ...m.removedNodes].every(isOwnNode) || (m.addedNodes.length === 0 && m.removedNodes.length === 0),
    );
    if (relevant) scheduleScan();
  }).observe(document.body, { childList: true, subtree: true, characterData: true });

  const composer = installComposer();
  chrome.runtime.onMessage.addListener((message: TabMessage) => {
    if (message.type === 'settings-changed') {
      settings = message.settings;
      scan();
    } else {
      composer(message);
    }
  });

  chrome.runtime
    .sendMessage({ type: 'get-settings' })
    .then((loaded: Settings | { error: string }) => {
      if (!('error' in loaded)) settings = loaded;
    })
    .catch(() => {})
    .finally(scan);
}

// The script may be injected twice (declared in the manifest and on demand).
const flag = '__civicProofContentScript';
const scope = globalThis as unknown as Record<string, boolean>;
if (!scope[flag] && document.body) {
  scope[flag] = true;
  main();
}
