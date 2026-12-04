// Checks every marker in one post or comment.

import { htmlToText, unescapeMarkdown } from './html-text.mjs';

const LOOKUP_TIMEOUT_MS = 8000;
const MAX_SEALED_BYTES = 4096;

/**
 * @typedef {object} SegmentCheck
 * @property {string} marker        The marker as displayed.
 * @property {number} words         Number of words the marker covers.
 * @property {object} result        The core's verification result (status, reason, claim_label, …).
 * @property {boolean} displayDiffers  True if the text fails as displayed but verifies as typed in Markdown.
 *
 * @typedef {object} ItemCheck
 * @property {SegmentCheck[]} segments  One entry per marker, in order.
 * @property {number} unsignedWords     Words after the last marker, which no marker covers.
 */

const countWords = (canonical) => (canonical ? canonical.split(/\s+/).length : 0);

/**
 * @param {object} options
 * @param {object} options.core      The loaded protocol core.
 * @param {object} options.policy    Trust policy (parsed JSON).
 * @param {string[]} [options.resolvers]  Resolver base URLs; defaults to the policy's.
 * @param {typeof fetch} [options.fetchImpl]
 * @param {() => Date} [options.now]
 */
export function createChecker({ core, policy, resolvers = policy.resolvers ?? [], fetchImpl = fetch, now = () => new Date() }) {
  const policyJson = JSON.stringify(policy);

  /** Asks the resolvers for a sealed proof. Mirrors what the browser extension does. */
  async function lookup(lookupId) {
    let unreachable = false;
    let withdrawn = false;
    for (const base of resolvers) {
      try {
        const response = await fetchImpl(`${base.replace(/\/+$/, '')}/v1/proofs/${lookupId}`, { signal: AbortSignal.timeout(LOOKUP_TIMEOUT_MS) });
        if (response.status === 200) {
          const bytes = Buffer.from(await response.arrayBuffer());
          if (bytes.length > MAX_SEALED_BYTES) continue;
          return { source: 'found', sealed: bytes.toString('base64url'), storedOn: response.headers.get('x-stored-on') ?? undefined };
        }
        if (response.status === 410) withdrawn = true;
        else if (response.status !== 404) unreachable = true;
      } catch {
        unreachable = true;
      }
    }
    // "Not found" is only certain if every resolver answered.
    if (withdrawn) return { source: 'withdrawn' };
    return { source: unreachable || !resolvers.length ? 'unreachable' : 'not_found' };
  }

  function verify(content, marker, found, today) {
    const storedOn = /^\d{4}-\d{2}-\d{2}$/.test(found.storedOn ?? '') ? found.storedOn : undefined;
    return JSON.parse(core.verify(content, marker, found.source, found.sealed, policyJson, today, storedOn, undefined));
  }

  /**
   * @param {{ html: string, markdown?: string }} item  Reddit's rendered HTML and, optionally, the Markdown source.
   * @returns {Promise<ItemCheck>}
   */
  async function check({ html, markdown }) {
    const displayed = htmlToText(html);
    const today = now().toISOString().slice(0, 10);
    const typed = markdown === undefined ? [] : JSON.parse(core.signed_segments(unescapeMarkdown(markdown)));
    const segments = [];
    for (const segment of JSON.parse(core.signed_segments(displayed))) {
      const found = await lookup(segment.lookup_id);
      const result = verify(segment.content, segment.marker, found, today);
      // A text can match as typed and still fail as displayed, for example when
      // Markdown formatting changes how it is shown. Readers see the displayed text,
      // so that is not "verified"; it is reported separately to explain the failure.
      let displayDiffers = false;
      if (result.reason === 'content_mismatch') {
        const asTyped = typed.find((candidate) => candidate.marker === segment.marker);
        displayDiffers = Boolean(asTyped) && verify(asTyped.content, segment.marker, found, today).status === 'verified';
      }
      segments.push({ marker: segment.marker, words: countWords(core.canonicalize(segment.content)), result, displayDiffers });
    }
    return { segments, unsignedWords: countWords(core.canonicalize(core.unsigned_tail(displayed))) };
  }

  return { check };
}
