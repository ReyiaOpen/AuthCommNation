// Text extraction from web pages.
//
// The protocol signs text, but platforms show DOM. To verify a marker, the verifier
// must reconstruct the text a reader sees before it. This walker approximates the
// browser's own rendering rules (like `innerText`, but up to an arbitrary position):
// hidden elements contribute nothing, block-level boxes and <br> are line breaks,
// collapsible white space counts as spaces, and emoji images contribute their alt text.
//
// Exactness is not required here: the result is canonicalized (`text-v1`) and then
// compared against a signed digest, so an imperfect extraction can only make a genuine
// message fail to verify, never make an altered one pass.

import { MAX_TEXT_LENGTH } from './config';

/** Attribute carried by every element this extension adds to a page. */
export const UI_ATTRIBUTE = 'data-civic-proof-ui';

/** Matches a well-formed marker. Detection only: the core re-validates every marker. */
export const MARKER_PATTERN = /\[cp1:(?:[A-Z]{2}:)?[A-Za-z0-9_-]{22}\]/g;

const SKIPPED_TAGS = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'TEXTAREA', 'INPUT', 'SELECT', 'OPTION', 'IFRAME', 'OBJECT', 'EMBED', 'CANVAS', 'VIDEO', 'AUDIO']);
const MAX_NODES = 5000;

export interface DomPosition {
  node: Text;
  offset: number;
}

export interface Extracted {
  /** The text before the stop position, back to the previous marker or the start of the root. */
  text: string;
  /** Where that text begins in the DOM, if it has any visible content. */
  start: DomPosition | null;
  /** Just past its last visible character. */
  end: DomPosition | null;
}

function lastMarkerEnd(data: string): number {
  let end = -1;
  for (const match of data.matchAll(MARKER_PATTERN)) end = match.index + match[0].length;
  return end;
}

/**
 * Extracts the rendered text of `root`, up to `stop` if given.
 *
 * Returns null if `stop` is not reachable inside `root` (for example because it sits
 * in a hidden element) or if the subtree is too large to be a single message.
 */
export function extractText(root: Element, stop?: DomPosition): Extracted | null {
  let text = '';
  let start: DomPosition | null = null;
  let end: DomPosition | null = null;
  let nodes = 0;
  let tooLarge = false;

  const appendText = (node: Text, preserve: boolean, until: number): void => {
    let data = node.data.slice(0, until);
    let from = 0;
    // An earlier marker ends the previous signed statement: start over after it.
    const markerEnd = lastMarkerEnd(data);
    if (markerEnd >= 0) {
      text = '';
      start = null;
      end = null;
      from = markerEnd;
      data = data.slice(markerEnd);
    }
    if (start === null) {
      const firstVisible = data.search(/\S/);
      if (firstVisible >= 0) start = { node, offset: from + firstVisible };
    }
    const visibleLength = data.trimEnd().length;
    if (visibleLength > 0) end = { node, offset: from + visibleLength };
    // Outside of pre-formatted text, line breaks in the source are rendered as spaces.
    text += preserve ? data : data.replace(/[\t\n\r\f]+/g, ' ');
  };

  /** Returns true once the stop position has been reached. */
  const walk = (node: Node, preserve: boolean): boolean => {
    if (++nodes > MAX_NODES || text.length > MAX_TEXT_LENGTH) {
      tooLarge = true;
      return true;
    }
    if (node instanceof Text) {
      if (stop && node === stop.node) {
        appendText(node, preserve, stop.offset);
        return true;
      }
      appendText(node, preserve, node.data.length);
      return false;
    }
    if (!(node instanceof HTMLElement) || SKIPPED_TAGS.has(node.tagName) || node.hasAttribute(UI_ATTRIBUTE)) return false;
    if (node.tagName === 'BR') {
      text += '\n';
      return false;
    }
    if (node.tagName === 'IMG') {
      text += (node as HTMLImageElement).alt;
      return false;
    }
    const style = getComputedStyle(node);
    if (style.display === 'none') return false;
    const block = !style.display.startsWith('inline') && style.display !== 'contents' && !style.display.startsWith('ruby');
    const whiteSpace = style.getPropertyValue('white-space-collapse') || style.whiteSpace;
    const preserveHere = /pre|break-spaces/.test(whiteSpace);
    if (block) text += '\n';
    for (let child = node.firstChild; child; child = child.nextSibling) {
      if (walk(child, preserveHere)) return true;
    }
    if (block) text += '\n';
    return false;
  };

  const reached = walk(root, false);
  if (tooLarge || (stop && !reached)) return null;
  return { text, start, end };
}
