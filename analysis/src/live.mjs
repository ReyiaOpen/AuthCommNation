// The same grouping as cluster.mjs, done on the side as comments arrive, one at a
// time. A platform or a moderator bot calls add() for every new comment and is
// told at once how many comments like it there are and how many people signed
// them.
//
// What it remembers: for each group a vector, and for each comment in it a few
// facts (signed or not, tag, day) under the comment's identifier. It keeps no text
// and no author. Groups that nobody has added to within the window are forgotten.

import { cosine, key, pack, unpack, vector, words } from './vectorize.mjs';

/**
 * @typedef {object} Records  Somewhere to keep small JSON values by name.
 * @property {(name: string) => Promise<Record<string, any> | undefined>} get
 * @property {(name: string, value: Record<string, any>) => Promise<void>} set
 */

/** What is known about a group from the facts kept on its comments. */
export function describe(items) {
  const signed = items.filter((item) => item.s);
  const markers = signed.map((item) => item.m).filter(Boolean);
  return {
    size: items.length,
    wordings: new Set(items.map((item) => item.w)).size,
    signed: signed.length,
    unsigned: items.length - signed.length,
    // The same signed post pasted more than once: every copy after the first.
    repeats: markers.length - new Set(markers).size,
    // A person has one tag a day, so across days this is an upper bound on people.
    people: new Set(signed.filter((item) => item.t).map((item) => `${item.d}|${item.t}`)).size,
  };
}

/**
 * @param {object} options
 * @param {Records} options.records
 * @param {number} [options.threshold]  Comments at least this alike share a group.
 * @param {number} [options.hours]      A group is forgotten when nothing joined it for this long.
 * @param {number} [options.alertAt]    Report `crossed` when a group reaches this size, and again each time it doubles. 0 for never.
 * @param {number} [options.maxGroups]
 * @param {number} [options.maxItems]   Per group.
 * @param {() => number} [options.now]
 */
export function createGrouper({ records, threshold = 0.5, hours = 24, alertAt = 0, maxGroups = 300, maxItems = 2000, now = () => Date.now() }) {
  const indexName = (scope) => `sim:${scope}`;
  const groupName = (scope, id) => `sim:${scope}:${id}`;

  /**
   * Adds a comment, or updates one added before.
   *
   * @param {string} scope  Where the comment was posted, for example a community's name. Groups never span scopes.
   * @param {import('./cluster.mjs').Comment} comment
   * @param {{ g: string, w: string }} [previous]  The `ref` returned when this comment was last added.
   * @returns {Promise<null | (ReturnType<typeof describe> & { crossed: boolean, ref: { g: string, w: string } })>}
   *   Null for a comment without words.
   */
  async function add(scope, comment, previous) {
    const list = words(comment.text);
    if (!list.length) return null;
    const wording = key(list.join(' '));
    const index = (await records.get(indexName(scope))) ?? { seq: 0, groups: [] };

    // Forget what nobody has added to within the window.
    const cutoff = now() - hours * 3_600_000;
    for (const stale of index.groups.filter((g) => g.at < cutoff)) await records.set(groupName(scope, stale.id), {});
    index.groups = index.groups.filter((g) => g.at >= cutoff);

    let group = previous?.w === wording ? index.groups.find((g) => g.id === previous.g) : undefined;
    if (previous && !group) {
      // Edited since: it leaves the group it was in.
      const old = await records.get(groupName(scope, previous.g));
      if (old?.items?.[comment.id]) {
        delete old.items[comment.id];
        await records.set(groupName(scope, previous.g), old);
      }
    }
    if (!group) {
      const vec = vector(comment.text);
      let bestScore = threshold;
      for (const candidate of index.groups) {
        const score = cosine(vec, unpack(candidate.c));
        if (score >= bestScore) [group, bestScore] = [candidate, score];
      }
      if (group) {
        // Move the group's vector toward the newcomer, in proportion to its size.
        const centre = unpack(group.c);
        for (let i = 0; i < centre.length; i += 1) centre[i] = centre[i] * group.n + vec[i];
        const length = Math.sqrt(centre.reduce((sum, x) => sum + x * x, 0)) || 1;
        group.c = pack(centre.map((x) => x / length));
      } else {
        group = { id: String((index.seq += 1)), c: pack(vec), n: 0, at: 0 };
        index.groups.push(group);
        if (index.groups.length > maxGroups) {
          const oldest = index.groups.filter((g) => g !== group).reduce((a, b) => (a.at <= b.at ? a : b));
          index.groups = index.groups.filter((g) => g !== oldest);
          await records.set(groupName(scope, oldest.id), {});
        }
      }
      group.n += 1;
    }
    group.at = now();

    const detail = (await records.get(groupName(scope, group.id))) ?? {};
    detail.items ??= {};
    delete detail.items[comment.id]; // so that an update moves to the end
    detail.items[comment.id] = {
      w: wording,
      s: Boolean(comment.signed),
      ...(comment.signed && comment.tag ? { t: comment.tag, d: comment.day ?? '' } : {}),
      ...(comment.signed && comment.marker ? { m: key(comment.marker) } : {}),
    };
    const names = Object.keys(detail.items);
    for (const name of names.slice(0, Math.max(0, names.length - maxItems))) delete detail.items[name];

    const stats = describe(Object.values(detail.items));
    let crossed = false;
    if (alertAt > 0 && stats.size >= alertAt) {
      const level = Math.floor(Math.log2(stats.size / alertAt));
      if (level > (detail.alerted ?? -1)) [detail.alerted, crossed] = [level, true];
    }
    await records.set(groupName(scope, group.id), detail);
    await records.set(indexName(scope), index);
    return { ...stats, crossed, ref: { g: group.id, w: wording } };
  }

  return { add };
}
