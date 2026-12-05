// Groups comments that say much the same thing, and counts the signed people
// behind each group. It answers the question a flooded debate or consultation
// raises: is this view held by many people, or repeated by a few?

import { METHOD, cosine, fingerprint, pack, vector, words } from './vectorize.mjs';

/**
 * @typedef {object} Comment
 * @property {string} id          Anything that names the comment.
 * @property {string} text        Its text. A marker in it is ignored.
 * @property {boolean} [signed]   True if a Civic Proof marker on it verified for exactly this text.
 * @property {string} [marker]    That marker. The same marker on two comments is the same signed post, copied.
 * @property {string} [tag]       The pseudonym tag from the verification result.
 * @property {string} [day]       The signing day from the verification result (YYYY-MM-DD).
 */

/** Comments at least this alike are put in one group, unless the caller says otherwise. */
export const DEFAULT_THRESHOLD = 0.5;

/**
 * @param {Comment[]} comments
 * @param {object} [options]
 * @param {number} [options.threshold]
 * @param {Map<string, ArrayLike<number>>} [options.vectors]  Vectors from another method, by comment id,
 *   for example from a language model. Without it the built-in word vector is used.
 * @param {string} [options.method]  The name of that other method, for the report.
 */
export function analyse(comments, { threshold = DEFAULT_THRESHOLD, vectors, method } = {}) {
  const groups = [];
  for (const comment of comments) {
    const own = vectors?.get(comment.id);
    if (vectors && !own) throw new Error(`no vector was supplied for comment ${comment.id}`);
    const vec = own ?? vector(comment.text);
    // Join the most similar group so far, or start a new one.
    let best = null, bestScore = threshold;
    for (const group of groups) {
      const score = cosine(vec, group.sum);
      if (score >= bestScore) [best, bestScore] = [group, score];
    }
    if (!best) groups.push((best = { sum: new Float64Array(vec.length), members: [] }));
    for (let i = 0; i < vec.length; i += 1) best.sum[i] += vec[i];
    best.members.push(comment);
  }
  return {
    method: vectors ? method ?? 'supplied vectors' : METHOD,
    threshold,
    comments: comments.length,
    groups: groups.map(({ members }) => describe(members)).sort((a, b) => b.size - a.size),
  };
}

function describe(members) {
  const signed = members.filter((m) => m.signed);
  // A tag belongs to one pseudonym on one day. Within a day, distinct tags are distinct people.
  const tagsByDay = new Map();
  for (const m of signed) {
    if (!m.tag) continue;
    const day = m.day ?? 'unknown day';
    tagsByDay.set(day, (tagsByDay.get(day) ?? new Set()).add(m.tag));
  }
  const markers = signed.map((m) => m.marker).filter(Boolean);
  const wordings = new Set(members.map((m) => words(m.text).join(' ')));
  return {
    size: members.length,
    wordings: wordings.size,
    signed: signed.length,
    unsigned: members.length - signed.length,
    // The same signed post pasted more than once: every copy after the first.
    repeats: markers.length - new Set(markers).size,
    people: Object.fromEntries([...tagsByDay].sort().map(([day, tags]) => [day, tags.size])),
    ids: members.map((m) => m.id),
    example: members[0].text.replace(/\[cp1:[^\]]*\]/g, '').trim().replace(/\s+/g, ' ').slice(0, 160),
  };
}

/**
 * One record per comment for another program to read: what is known about the
 * signature, a fingerprint, and the vector.
 */
export function exportRecords(comments) {
  return comments.map((c) => ({
    id: c.id,
    signed: Boolean(c.signed),
    ...(c.marker ? { marker: c.marker } : {}),
    ...(c.tag ? { tag: c.tag } : {}),
    ...(c.day ? { day: c.day } : {}),
    words: words(c.text).length,
    fingerprint: fingerprint(c.text),
    method: METHOD,
    vector: pack(vector(c.text)),
  }));
}

/** The report in plain words. */
export function summarise(report) {
  const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
  const lines = [`${plural(report.comments, 'comment')} in ${plural(report.groups.length, 'group')} (method ${report.method}, alike at ${report.threshold} or more)`];
  report.groups.forEach((g, i) => {
    lines.push('', `${i + 1}. ${plural(g.size, 'comment')} in ${plural(g.wordings, 'wording')}`);
    const days = Object.entries(g.people);
    const people = days.length ? `, from ${days.map(([day, n]) => `${plural(n, 'person', 'people')} on ${day}`).join(' and ')}` : '';
    lines.push(`   signed: ${g.signed}${people}`);
    lines.push(`   not signed: ${g.unsigned}`);
    if (g.repeats) lines.push(`   copies of an already counted signed post: ${g.repeats}`);
    lines.push(`   for example: "${g.example}"`);
  });
  return lines.join('\n');
}
