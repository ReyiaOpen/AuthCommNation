// Handles one post or comment: check it, decide, and carry the decision out.
//
// This is everything that does not depend on how content reaches the bot. The
// polling bot (bot.mjs) and the Devvit app (reddit-devvit/) both call it, each with
// its own way of talking to Reddit and of remembering what was done.

import { classify, decide } from './decide.mjs';

/** Minutes to wait before each further try at a proof that could not be fetched. */
export const RETRY_MINUTES = [1, 5, 30, 120, 720];

const DAY = (ms) => new Date(ms).toISOString().slice(0, 10);

/** True if something posted at `created` was posted on `day` (UTC), allowing an hour past midnight. */
export const postedOnDay = (created, day) => DAY(created) === day || DAY(created - 3_600_000) === day;

/**
 * @typedef {object} Item  A post or comment, reduced to what the bot needs.
 * @property {string} name      Reddit fullname, for example `t1_abc`.
 * @property {'comment' | 'post'} kind
 * @property {string} author
 * @property {string} [html]    Reddit's rendered HTML, where the platform provides it.
 * @property {string} markdown  The Markdown source.
 * @property {number | boolean} edited  Changes whenever the content is edited.
 * @property {number} [created]  When it was posted, in milliseconds since 1970.
 * @property {string} [subreddit]
 * @property {string | null} [distinguished]
 * @property {boolean} [removed]
 *
 * @typedef {object} RedditActions
 * @property {(parent: string, text: string) => Promise<string | null>} reply  Returns the new comment's fullname.
 * @property {(name: string, text: string) => Promise<unknown>} editText
 * @property {(name: string) => Promise<unknown>} distinguish
 * @property {(name: string) => Promise<unknown>} remove
 * @property {(name: string, reason: string) => Promise<unknown>} report
 * @property {(name: string) => Promise<unknown>} delete
 *
 * @typedef {object} Records  What the bot remembers about each item.
 * @property {(name: string) => Promise<Record<string, any> | undefined>} get
 * @property {(name: string, record: Record<string, any>) => Promise<void>} set
 */

/**
 * @param {object} options
 * @param {RedditActions} options.reddit
 * @param {{ check(item: { html?: string, markdown?: string }): Promise<import('./checker.mjs').ItemCheck> }} options.checker
 * @param {Record<string, any>} options.settings  Configuration with defaults applied (see decide.mjs).
 * @param {Records} options.records
 * @param {{ info(message: string): void, warn(message: string): void }} [options.log]
 * @param {() => number} [options.now]
 */
export function createModerator({ reddit, checker, settings, records, log = console, now = () => Date.now() }) {
  const exempt = new Set([...(settings.exempt ?? []), settings.username].filter(Boolean).map((name) => String(name).toLowerCase()));

  /** Performs one change on Reddit, or only says so in a dry run. */
  async function act(description, perform) {
    if (settings.dryRun) {
      log.info(`[dry run] would ${description}`);
      return null;
    }
    log.info(description);
    return perform();
  }

  const remember = (item, record) => records.set(item.name, { ...record, edited: item.edited, checkedAt: now() });

  /**
   * Counts this item under each pseudonym tag it verifiably carries, and notes how
   * many signed messages that pseudonym has made here that day.
   *
   * A tag is scoped to the day the signer states. It only counts as today's if the
   * message was also posted that day; otherwise a signer could pick another date to
   * get a fresh tag. A statement signed earlier and quoted later is still verified,
   * it is just not counted, and the reply gives its date.
   */
  async function countPseudonyms(item, check) {
    for (const segment of check.segments) {
      const tag = segment.result.pseudonym;
      if (classify(segment) !== 'verified' || !tag) continue;
      if (item.created !== undefined && !postedOnDay(item.created, segment.result.signed_on)) {
        segment.staleDate = true;
        continue;
      }
      const key = `nym:${item.subreddit ?? ''}:${tag}`;
      const items = (await records.get(key))?.items ?? [];
      if (!items.includes(item.name)) {
        items.push(item.name);
        await records.set(key, { items: items.slice(-1000), checkedAt: now() });
      }
      segment.ordinal = items.indexOf(item.name) + 1;
      segment.overLimit = settings.dailyLimit > 0 && segment.ordinal > settings.dailyLimit;
    }
  }

  /** True for content the bot never acts on: its own, exempt accounts', removed or deleted. */
  const isSkipped = (item) => Boolean(item.removed) || item.author === '[deleted]' || exempt.has(String(item.author).toLowerCase());

  /**
   * @param {Item} item
   * @param {{ required?: boolean }} [context]  `required`: the item is a comment in a thread that accepts only signed comments.
   * @returns {Promise<{ acted: boolean, retryAt?: number }>} `retryAt` is set when a proof could not be fetched and another try is due.
   */
  async function handle(item, { required = false } = {}) {
    const previous = await records.get(item.name);
    if (isSkipped(item)) {
      await remember(item, {});
      return { acted: false };
    }
    // Most content has no marker. Skip it without any lookups.
    const mayHoldMarker = `${item.html ?? ''}${item.markdown ?? ''}`.includes('cp1:');
    if (!mayHoldMarker && !required && !previous?.replyName) {
      await remember(item, {});
      return { acted: false };
    }

    const check = await checker.check(item);
    await countPseudonyms(item, check);
    const decision = decide({ check, settings, required, previous });
    const record = { replyName: previous?.replyName, replyText: previous?.replyText, reported: previous?.reported, removed: previous?.removed, signature: decision.signature };

    if (decision.remove && !record.removed) {
      await act(`remove ${item.name}`, () => reddit.remove(item.name));
      record.removed = !settings.dryRun;
    }
    if (decision.report && record.reported !== decision.report) {
      await act(`report ${item.name}: ${decision.report}`, () => reddit.report(item.name, decision.report));
      if (!settings.dryRun) record.reported = decision.report;
    }
    if (decision.replyText !== null && !record.replyName) {
      const name = await act(`reply to ${item.name}`, () => reddit.reply(item.name, decision.replyText));
      if (name) {
        record.replyName = name;
        record.replyText = decision.replyText;
        if (settings.distinguish) {
          await Promise.resolve(reddit.distinguish(name)).catch((error) => log.warn(`Could not mark ${name} as a moderator comment: ${error.message}`));
        }
      }
    } else if (decision.replyText !== null && record.replyText !== decision.replyText) {
      await act(`update reply ${record.replyName} on ${item.name}`, () => reddit.editText(record.replyName, decision.replyText));
      if (!settings.dryRun) record.replyText = decision.replyText;
    } else if (decision.replyText === null && record.replyName) {
      // The markers are gone, so the earlier reply no longer describes anything.
      await act(`delete reply ${record.replyName} on ${item.name}`, () => reddit.delete(record.replyName));
      if (!settings.dryRun) record.replyName = record.replyText = undefined;
    }

    if (decision.retry) {
      const attempt = previous?.retries ?? 0;
      if (attempt < RETRY_MINUTES.length) {
        record.retries = attempt + 1;
        record.retryAt = now() + RETRY_MINUTES[attempt] * 60_000;
      }
    }
    await remember(item, record);
    return { acted: true, retryAt: record.retryAt };
  }

  return { handle, isSkipped };
}
