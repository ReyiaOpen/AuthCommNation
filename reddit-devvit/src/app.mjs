// @ts-check
// The Devvit app's logic: turn Reddit's events into items, check them, act.
//
// Everything Devvit provides is passed in, so this file runs unchanged in tests
// with stand-ins. src/server/index.mjs wires in the real clients.

import { createChecker } from '../../reddit-bot/src/checker.mjs';
import { withDefaults } from '../../reddit-bot/src/decide.mjs';
import { createModerator } from '../../reddit-bot/src/moderator.mjs';

const RECORD_DAYS = 90;
const MODERATOR_CACHE_MS = 5 * 60_000;
const LOCK_SECONDS = 30;

/**
 * @typedef {import('@devvit/web/server').RedditClient} RedditClient
 * @typedef {import('@devvit/web/shared').OnCommentCreateRequest | import('@devvit/web/shared').OnCommentUpdateRequest} CommentEvent
 * @typedef {import('@devvit/web/shared').OnPostCreateRequest | import('@devvit/web/shared').OnPostUpdateRequest} PostEvent
 * @typedef {`t1_${string}`} T1
 * @typedef {`t3_${string}`} T3
 */

const fullname = (/** @type {'t1_' | 't3_'} */ prefix, /** @type {string} */ id) => (id.startsWith(prefix) ? id : `${prefix}${id}`);
const isComment = (/** @type {string} */ name) => name.startsWith('t1_');
const sleep = (/** @type {number} */ ms) => new Promise((resolve) => setTimeout(resolve, ms));
/** Event timestamps as milliseconds, whether Reddit sent seconds or milliseconds. */
const toMillis = (/** @type {number | undefined} */ time) => (time ? (time < 1e12 ? time * 1000 : time) : undefined);

/** Subreddit settings as the moderator's configuration. */
export function toSettings(/** @type {Record<string, unknown>} */ values, /** @type {string | undefined} */ appUser) {
  const flair = String(values.requireFlair ?? '').trim();
  return withDefaults({
    username: appUser,
    reply: { verified: values.replyVerified !== false, mismatch: values.replyOther !== false },
    report: { mismatch: values.reportMismatch !== false },
    remove: { mismatch: values.removeMismatch === true },
    require: flair ? { postFlair: flair, action: values.requireAction === 'report' ? 'report' : 'remove', reply: values.requireNotice !== false } : null,
    dailyLimit: Math.max(0, Math.floor(Number(values.dailyLimit) || 0)),
    overLimit: values.overLimitAction === 'remove' ? 'remove' : 'report',
    similarAlert: Math.max(0, Math.floor(Number(values.similarAlert) || 0)),
    exempt: String(values.exempt ?? 'AutoModerator').split(',').map((name) => name.trim().replace(/^u\//i, '')).filter(Boolean),
    infoUrl: /^https:\/\/[^\s()[\]<>"']+$/.test(String(values.infoUrl ?? '')) ? String(values.infoUrl) : null,
  });
}

/**
 * @param {object} deps
 * @param {Pick<RedditClient, 'submitComment' | 'getCommentById' | 'getPostById' | 'remove' | 'report' | 'getAppUser' | 'getModerators'>} deps.reddit
 * @param {Pick<import('@devvit/web/server').RedisClient, 'get' | 'set' | 'del'>} deps.redis
 * @param {Pick<import('@devvit/web/server').SettingsClient, 'getAll'>} deps.settings
 * @param {Pick<import('@devvit/web/server').SchedulerClient, 'runJob'>} deps.scheduler
 * @param {() => any} deps.loadCore        Returns the started protocol core, or throws.
 * @param {object} deps.demoPolicy         The trust policy used when none is configured.
 * @param {typeof fetch} [deps.fetchImpl]
 * @param {Pick<Console, 'info' | 'warn' | 'error'>} [deps.log]
 * @param {() => number} [deps.now]
 */
export function createApp({ reddit, redis, settings, scheduler, loadCore, demoPolicy, fetchImpl = fetch, log = console, now = () => Date.now() }) {
  /** @type {string | undefined} */
  let appUser;
  /** @type {any} */
  let core;
  let coreFailed = false;
  /** @type {Map<string, { value: boolean, at: number }>} */
  const moderatorCache = new Map();

  /** What the moderation step needs from Reddit, in terms of Devvit's client. */
  const actions = {
    reply: async (/** @type {string} */ parent, /** @type {string} */ text) => (await reddit.submitComment({ id: /** @type {T1 | T3} */ (parent), text, runAs: 'APP' })).id,
    editText: async (/** @type {string} */ name, /** @type {string} */ text) => (await reddit.getCommentById(/** @type {T1} */ (name))).edit({ text }),
    distinguish: async (/** @type {string} */ name) => (await reddit.getCommentById(/** @type {T1} */ (name))).distinguish(),
    remove: (/** @type {string} */ name) => reddit.remove(/** @type {T1 | T3} */ (name), false),
    report: async (/** @type {string} */ name, /** @type {string} */ reason) =>
      reddit.report(isComment(name) ? await reddit.getCommentById(/** @type {T1} */ (name)) : await reddit.getPostById(/** @type {T3} */ (name)), { reason }),
    delete: async (/** @type {string} */ name) => (await reddit.getCommentById(/** @type {T1} */ (name))).delete(),
  };

  /** What the bot remembers about each item, kept in the app's Redis for a limited time. */
  const records = {
    get: async (/** @type {string} */ name) => {
      const stored = await redis.get(`item:${name}`);
      return stored ? JSON.parse(stored) : undefined;
    },
    set: async (/** @type {string} */ name, /** @type {Record<string, any>} */ record) => {
      await redis.set(`item:${name}`, JSON.stringify(record), { expiration: new Date(now() + RECORD_DAYS * 86_400_000) });
    },
  };

  /** Builds the moderation step from the subreddit's current settings, or null if nothing can be checked. */
  async function moderatorFor() {
    if (coreFailed) return null;
    try {
      core ??= loadCore();
    } catch (error) {
      coreFailed = true;
      log.error(`The protocol core could not start, so nothing will be checked: ${error instanceof Error ? error.message : error}`);
      return null;
    }
    const values = /** @type {Record<string, unknown>} */ (await settings.getAll());
    const resolver = String(values.resolverUrl ?? '').trim();
    if (!/^https:\/\/[^\s/]+/.test(resolver)) {
      log.warn('No proof store address is set in the app settings, so nothing can be checked.');
      return null;
    }
    let policy = demoPolicy;
    if (String(values.trustPolicy ?? '').trim()) {
      try {
        policy = JSON.parse(String(values.trustPolicy));
      } catch {
        log.error('The trust policy in the app settings is not valid JSON, so nothing will be checked.');
        return null;
      }
    }
    appUser ??= (await reddit.getAppUser())?.username;
    const moderatorSettings = toSettings(values, appUser);
    const checker = createChecker({ core, policy, resolvers: [resolver], fetchImpl, now: () => new Date(now()) });
    return { moderator: createModerator({ reddit: actions, checker, settings: moderatorSettings, records, log, now }), settings: moderatorSettings };
  }

  async function isModerator(/** @type {string} */ subredditName, /** @type {string} */ username) {
    const key = `${subredditName}/${username}`.toLowerCase();
    const cached = moderatorCache.get(key);
    if (cached && now() - cached.at < MODERATOR_CACHE_MS) return cached.value;
    let value = false;
    try {
      value = (await reddit.getModerators({ subredditName, username }).all()).length > 0;
    } catch (error) {
      log.warn(`Could not look up moderators of r/${subredditName}: ${error instanceof Error ? error.message : error}`);
    }
    moderatorCache.set(key, { value, at: now() });
    return value;
  }

  /**
   * Handles one item, once at a time: Reddit can deliver two events for the same
   * content close together, and two replies must not result.
   * @param {import('../../reddit-bot/src/moderator.mjs').Item} item
   * @param {() => Promise<boolean>} required
   */
  async function run(item, required) {
    const ready = await moderatorFor();
    if (!ready) return;
    const lock = `lock:${item.name}`;
    for (let attempt = 0; attempt < 6; attempt++) {
      if (await redis.set(lock, '1', { nx: true, expiration: new Date(now() + LOCK_SECONDS * 1000) })) break;
      await sleep(500);
    }
    try {
      const isRequired = !ready.moderator.isSkipped(item) && (await required());
      const { retryAt } = await ready.moderator.handle(item, { required: isRequired });
      if (retryAt) await scheduler.runJob({ name: 'recheck', data: { name: item.name, required: isRequired }, runAt: new Date(retryAt) });
    } finally {
      await redis.del(lock);
    }
  }

  /** @param {CommentEvent} event */
  async function onComment(event) {
    const { comment, post, subreddit } = event;
    if (!comment || comment.deleted || comment.spam) return;
    const author = event.author?.name || comment.author;
    const item = {
      name: fullname('t1_', comment.id), kind: /** @type {const} */ ('comment'), author, markdown: comment.body,
      edited: comment.lastModifiedAt || false, created: toMillis(comment.createdAt), subreddit: subreddit?.name,
    };
    await run(item, async () => {
      const values = /** @type {Record<string, unknown>} */ (await settings.getAll());
      const flair = String(values.requireFlair ?? '').trim().toLowerCase();
      if (!flair || (post?.linkFlair?.text ?? '').trim().toLowerCase() !== flair) return false;
      return !(subreddit?.name && (await isModerator(subreddit.name, author)));
    });
  }

  /** @param {PostEvent} event */
  async function onPost(event) {
    const { post } = event;
    if (!post || post.deleted || post.spam || !post.isSelf) return;
    const name = fullname('t3_', post.id);
    let html;
    if (post.selftext.includes('cp1:')) {
      // For posts Reddit's own rendering is available, which settles what is displayed.
      html = await reddit.getPostById(/** @type {T3} */ (name)).then((full) => full.bodyHtml, () => undefined);
    }
    const item = {
      name, kind: /** @type {const} */ ('post'), author: event.author?.name ?? '', html, markdown: post.selftext,
      edited: post.updatedAt || false, created: toMillis(post.createdAt), subreddit: event.subreddit?.name,
    };
    await run(item, async () => false);
  }

  /** A second look at an item whose proof could not be fetched earlier. */
  async function onRecheck(/** @type {{ data?: { name?: unknown, required?: unknown } }} */ event) {
    const name = String(event.data?.name ?? '');
    if (!/^t[13]_[a-z0-9]+$/i.test(name)) return;
    /** @type {import('../../reddit-bot/src/moderator.mjs').Item} */
    let item;
    if (isComment(name)) {
      const comment = await reddit.getCommentById(/** @type {T1} */ (name));
      item = { name, kind: 'comment', author: comment.authorName, markdown: comment.body, edited: comment.edited, removed: comment.removed, created: comment.createdAt.getTime(), subreddit: comment.subredditName };
    } else {
      const post = await reddit.getPostById(/** @type {T3} */ (name));
      item = { name, kind: 'post', author: post.authorName, html: post.bodyHtml, markdown: post.body ?? '', edited: post.edited, removed: post.removed, created: post.createdAt.getTime(), subreddit: post.subredditName };
    }
    await run(item, async () => event.data?.required === true);
  }

  /**
   * Tells a moderator whether the app can work here at all: whether the core runs
   * in this runtime, whether the settings are usable, whether the proof store answers.
   * @returns {Promise<import('@devvit/web/shared').UiResponse>}
   */
  async function selfCheck() {
    const findings = [];
    let ok = true;
    const fail = (/** @type {string} */ text) => {
      ok = false;
      findings.push(text);
    };
    try {
      core ??= loadCore();
      findings.push(`Core: running (protocol ${core.protocol_version()}).`);
    } catch (error) {
      fail(`Core: cannot start here (${error instanceof Error ? error.message : error}).`);
    }
    /** @type {Record<string, unknown> | undefined} */
    let values;
    try {
      values = /** @type {Record<string, unknown>} */ (await settings.getAll());
    } catch (error) {
      fail(`Settings: could not be read (${error instanceof Error ? error.message : error}).`);
    }
    if (values) {
      const policyText = String(values.trustPolicy ?? '').trim();
      try {
        const policy = policyText ? JSON.parse(policyText) : demoPolicy;
        findings.push(`Trust policy: ${policyText ? 'custom' : 'built-in demo'}, ${policy.issuers?.length ?? 0} issuer(s).`);
      } catch {
        fail('Trust policy: not valid JSON.');
      }
      const resolver = String(values.resolverUrl ?? '').trim();
      if (!/^https:\/\/[^\s/]+/.test(resolver)) fail('Proof store: no https address set.');
      else {
        try {
          const response = await fetchImpl(`${resolver.replace(/\/+$/, '')}/`, { signal: AbortSignal.timeout(8000) });
          findings.push(`Proof store: answered (${response.status}).`);
        } catch (error) {
          fail(`Proof store: not reachable. Is its domain approved for this app? (${error instanceof Error ? error.message : error})`);
        }
      }
    }
    return { showToast: { text: findings.join(' '), appearance: ok ? 'success' : 'neutral' } };
  }

  return { onComment, onPost, onRecheck, selfCheck };
}
