// Records for a shared research database: what a comment contributes when
// government and researchers are to study public debate without learning who
// anyone is. See docs/research-database.md for the design and its limits.
//
// A record holds no text, no name, no account and no time of day. The pseudonym
// tag is scrambled with a secret that only the database holds, together with the
// day, so that a record cannot be matched to proofs outside the database and
// nothing in it follows a person for more than one day.

import { createHmac } from 'node:crypto';

import { METHOD, fingerprint, pack, vector, words } from './vectorize.mjs';

/** The record format's name. */
export const RECORD = 'civic-proof/research-record/v1';

const scramble = (secret, ...parts) => createHmac('sha256', secret).update(parts.join('\n')).digest('hex').slice(0, 32);

/**
 * @param {import('./cluster.mjs').Comment[]} comments
 * @param {object} options
 * @param {string | Uint8Array} options.secret  Known only to the database. At least 32 bytes.
 * @param {string} options.place   Where the comments were posted, as coarsely as the purpose allows.
 * @param {string} options.day     The day they were posted (YYYY-MM-DD). One call covers one day.
 */
export function researchRecords(comments, { secret, place, day }) {
  if (!secret || secret.length < 32) throw new Error('the database secret has to be at least 32 bytes');
  if (!/^\d{4}-\d{2}-\d{2}$/.test(String(day))) throw new Error('a day is written YYYY-MM-DD');
  return comments.map((c) => ({
    record: RECORD,
    day,
    place,
    signed: Boolean(c.signed),
    // The same person on the same day gets the same value, here and nowhere else.
    // On another day, or for another place's lasting tag, the value is unrelated.
    ...(c.signed && c.tag ? { person: scramble(secret, 'person', day, c.tag) } : {}),
    // Copies of one signed post share this value.
    ...(c.signed && c.marker ? { post: scramble(secret, 'post', c.marker) } : {}),
    words: words(c.text).length,
    fingerprint: fingerprint(c.text),
    method: METHOD,
    vector: pack(vector(c.text)),
  }));
}
