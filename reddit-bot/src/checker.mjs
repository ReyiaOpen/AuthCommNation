// Checks every marker in one post or comment.

import { htmlToText, unescapeMarkdown } from './html-text.mjs';
import { markdownToText } from './markdown-text.mjs';

const LOOKUP_TIMEOUT_MS = 8000;
const MAX_SEALED_BYTES = 4096;
// A marker as it may appear in Markdown source, where Reddit's editor escapes punctuation.
const MARKER_IN_SOURCE = /\\?\[cp1:(?:[A-Z]{2}:)?(?:\\?[A-Za-z0-9_-]){22}\\?\]/g;

/**
 * @typedef {object} SegmentCheck
 * @property {string} marker   The marker.
 * @property {number} words    Number of words the marker covers.
 * @property {object} result   The core's verification result (status, reason, claim_label, …).
 * @property {boolean} unconfirmed  A signature matches this text, but not in a form the bot can be
 *                                  sure readers see (for example because of Markdown formatting).
 * @property {boolean} unclear      The displayed text could not be worked out with certainty,
 *                                  and nothing matched.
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
  const isMarker = (text) => JSON.parse(core.signed_segments(text)).length === 1;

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
          const sealed = bytes.toString('base64url');
          return { source: 'found', sealed, storedOn: storageDay(response, lookupId, sealed) };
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

  /**
   * The day a proof is shown to have been stored. Credentials last a month, so for
   * anything older this is what verification rests on. It comes from the resolver's
   * signed receipt whenever the policy names receipt keys, and from the plain header
   * only if it names none.
   */
  function storageDay(response, lookupId, sealed) {
    if (policy.receipt_keys?.length) {
      const header = response.headers.get('x-receipt');
      if (!header) return undefined;
      try {
        return core.receipt_date(Buffer.from(header, 'base64url').toString('utf8'), lookupId, sealed, policyJson) ?? undefined;
      } catch {
        return undefined;
      }
    }
    return response.headers.get('x-stored-on') ?? undefined;
  }

  function verify(content, marker, found, today) {
    const storedOn = /^\d{4}-\d{2}-\d{2}$/.test(found.storedOn ?? '') ? found.storedOn : undefined;
    return JSON.parse(core.verify(content, marker, found.source, found.sealed, policyJson, today, storedOn, undefined));
  }

  /**
   * Splits Markdown source at its markers and reads each part on its own, so that
   * formatting in one part does not cast doubt on another.
   * @returns {{ parts: { marker: string, content: string, exact: boolean, typed: string }[], tail: string }}
   */
  function splitSource(markdown) {
    const parts = [];
    let from = 0;
    for (const match of markdown.matchAll(MARKER_IN_SOURCE)) {
      const marker = unescapeMarkdown(match[0]);
      if (!isMarker(marker)) continue; // shaped like a marker but not one: ordinary text
      const source = markdown.slice(from, match.index);
      parts.push({ marker, ...readSource(source), typed: unescapeMarkdown(source) });
      from = match.index + match[0].length;
    }
    return { parts, tail: markdownToText(markdown.slice(from)).text };
  }
  const readSource = (source) => {
    const { text, exact } = markdownToText(source);
    return { content: text, exact };
  };

  /**
   * @param {{ html?: string, markdown?: string }} item  Reddit's rendered HTML where available,
   *   and the Markdown source. With HTML the displayed text is certain. With Markdown alone it
   *   is certain only for plain text; see markdown-text.mjs.
   * @returns {Promise<ItemCheck>}
   */
  async function check({ html, markdown }) {
    const today = now().toISOString().slice(0, 10);
    const segments = [];
    const add = async (marker, content, { exact, typed }) => {
      const lookupId = core.lookup_id(marker);
      const found = await lookup(lookupId);
      let result = verify(content, marker, found, today);
      // A signature can match a text in a form readers may not be shown: the Markdown
      // as typed, or a reading of formatted text that is only a best guess. That is
      // never reported as verified. It is reported separately, to explain the failure.
      let unconfirmed = false;
      let unclear = false;
      if (result.status === 'verified' && !exact) unconfirmed = true;
      else if (result.reason === 'content_mismatch') {
        unconfirmed = typed !== undefined && verify(typed, marker, found, today).status === 'verified';
        unclear = !unconfirmed && !exact;
      }
      if (unconfirmed) result = { status: 'invalid', reason: 'content_mismatch', integrity: false, demo_issuer: false, warnings: [] };
      segments.push({ marker, words: countWords(core.canonicalize(content)), result, unconfirmed, unclear });
    };

    if (html) {
      const displayed = htmlToText(html);
      const typed = markdown === undefined ? [] : JSON.parse(core.signed_segments(unescapeMarkdown(markdown)));
      for (const segment of JSON.parse(core.signed_segments(displayed))) {
        await add(segment.marker, segment.content, { exact: true, typed: typed.find((candidate) => candidate.marker === segment.marker)?.content });
      }
      return { segments, unsignedWords: countWords(core.canonicalize(core.unsigned_tail(displayed))) };
    }

    const { parts, tail } = splitSource(String(markdown ?? ''));
    for (const part of parts) await add(part.marker, part.content, part);
    return { segments, unsignedWords: countWords(core.canonicalize(tail)) };
  }

  return { check };
}
