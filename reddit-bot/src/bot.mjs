// The polling loop: find new and edited posts and comments, check their markers,
// and carry out what decide.mjs says.

import { readFileSync, renameSync, writeFileSync } from 'node:fs';

import { decide, withDefaults } from './decide.mjs';

const MAX_REMEMBERED = 5000;
const RETRY_MINUTES = [1, 5, 30, 120, 720];
const FLAIR_TTL_MS = 5 * 60_000;

/** Keeps the bot's memory in a JSON file, written atomically. */
export function fileStore(path) {
  return {
    load() {
      try {
        return JSON.parse(readFileSync(path, 'utf8'));
      } catch (error) {
        if (error.code === 'ENOENT') return null;
        throw new Error(`Could not read the state file ${path}: ${error.message}`);
      }
    },
    save(state) {
      writeFileSync(`${path}.tmp`, JSON.stringify(state));
      renameSync(`${path}.tmp`, path);
    },
  };
}

/** Keeps the bot's memory for the lifetime of the process only. */
export function memoryStore(initial = null) {
  let state = initial;
  return { load: () => state, save: (next) => (state = structuredClone(next)) };
}

/**
 * @param {object} options
 * @param {ReturnType<import('./reddit.mjs').createReddit>} options.reddit
 * @param {ReturnType<import('./checker.mjs').createChecker>} options.checker
 * @param {object} options.config   See config.example.json.
 * @param {{ load(): object | null, save(state: object): void }} options.store
 */
export function createBot({ reddit, checker, config, store, log = console, now = () => Date.now() }) {
  const settings = withDefaults(config);
  if (!Array.isArray(settings.subreddits) || !settings.subreddits.length) throw new Error('The configuration names no subreddits.');
  const state = store.load() ?? { initialized: false, items: {} };
  const flairs = new Map(); // post fullname -> { flair, at }
  const exempt = new Set([...settings.exempt, settings.username].filter(Boolean).map((name) => name.toLowerCase()));
  let warnedAboutEdited = false;

  /** Performs one change on Reddit, or only says so in a dry run. */
  async function act(description, perform) {
    if (settings.dryRun) {
      log.info(`[dry run] would ${description}`);
      return null;
    }
    log.info(description);
    return perform();
  }

  async function flairOf(postName) {
    const cached = flairs.get(postName);
    if (cached && now() - cached.at < FLAIR_TTL_MS) return cached.flair;
    const [post] = await reddit.info([postName]);
    flairs.set(postName, { flair: post?.postFlair ?? null, at: now() });
    return post?.postFlair ?? null;
  }

  async function isRequired(item) {
    if (!settings.require || item.kind !== 'comment' || item.distinguished) return false;
    const flair = await flairOf(item.postName);
    return typeof flair === 'string' && flair.trim().toLowerCase() === settings.require.postFlair.trim().toLowerCase();
  }

  const remember = (item, record) => {
    state.items[item.name] = { ...record, edited: item.edited, checkedAt: now() };
  };

  async function process(item) {
    const previous = state.items[item.name];
    const required = await isRequired(item);
    // Most content has no marker. Skip it without any lookups.
    if (!item.html.includes('cp1:') && !required && !previous?.replyName) return remember(item, {});

    const decision = decide({ check: await checker.check(item), settings, required, previous });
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
          await reddit.distinguish(name).catch((error) => log.warn(`Could not mark ${name} as a moderator comment: ${error.message}`));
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
    remember(item, record);
  }

  const skipped = (item) => item.removed || item.author === '[deleted]' || exempt.has(item.author.toLowerCase());

  function prune() {
    const names = Object.keys(state.items);
    if (names.length <= MAX_REMEMBERED) return;
    // Forget the oldest first, but never an item the bot has acted on recently enough to matter.
    names.sort((a, b) => state.items[a].checkedAt - state.items[b].checkedAt);
    for (const name of names.slice(0, names.length - MAX_REMEMBERED)) delete state.items[name];
  }

  /** Looks at Reddit once and handles whatever is new, edited or due for another try. */
  async function runOnce() {
    const subreddits = settings.subreddits;
    const posts = await reddit.newPosts(subreddits);
    const comments = await reddit.newComments(subreddits);
    for (const post of posts) flairs.set(post.name, { flair: post.postFlair, at: now() });
    let edited = [];
    try {
      edited = await reddit.edited(subreddits);
    } catch (error) {
      if (error.status !== 403 && error.status !== 404) throw error;
      if (!warnedAboutEdited) log.warn('Cannot list edited content, so edits made after a check may go unnoticed. The bot account needs moderator access with the "posts" permission.');
      warnedAboutEdited = true;
    }

    if (!state.initialized) {
      state.initialized = true;
      if (!settings.backfill) {
        // Start from now: what is already there is not acted on.
        for (const item of [...posts, ...comments]) remember(item, {});
        store.save(state);
        return { handled: 0 };
      }
    }

    const todo = new Map();
    for (const item of [...posts, ...comments, ...edited].reverse()) {
      const previous = state.items[item.name];
      if (!previous || previous.edited !== item.edited) todo.set(item.name, item);
    }
    const due = Object.keys(state.items).filter((name) => state.items[name].retryAt <= now() && !todo.has(name));
    for (const item of await reddit.info(due.slice(0, 100))) todo.set(item.name, item);

    let handled = 0;
    for (const item of todo.values()) {
      if (skipped(item)) {
        remember(item, {});
        continue;
      }
      try {
        await process(item);
        handled++;
      } catch (error) {
        // Left unrecorded, so the next round tries again.
        log.error(`Could not handle ${item.name}: ${error.message}`);
      }
    }
    prune();
    store.save(state);
    return { handled };
  }

  /** Polls until the signal aborts. */
  async function run(signal) {
    log.info(`Watching r/${settings.subreddits.join(', r/')} every ${settings.pollSeconds} s${settings.dryRun ? ' (dry run: nothing will be posted)' : ''}`);
    while (!signal?.aborted) {
      try {
        await runOnce();
      } catch (error) {
        log.error(`Round failed: ${error.message}`);
      }
      await new Promise((resolve) => {
        const timer = setTimeout(resolve, settings.pollSeconds * 1000);
        signal?.addEventListener('abort', () => (clearTimeout(timer), resolve()), { once: true });
      });
    }
  }

  return { runOnce, run, state };
}
