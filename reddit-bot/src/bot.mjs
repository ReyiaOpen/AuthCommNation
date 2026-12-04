// The polling loop: find new and edited posts and comments, check their markers,
// and carry out what decide.mjs says.

import { readFileSync, renameSync, writeFileSync } from 'node:fs';

import { withDefaults } from './decide.mjs';
import { createModerator } from './moderator.mjs';

const MAX_REMEMBERED = 5000;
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
  let warnedAboutEdited = false;
  const records = {
    get: async (name) => state.items[name],
    set: async (name, record) => void (state.items[name] = record),
  };
  const moderator = createModerator({ reddit, checker, settings, records, log, now });

  async function flairOf(postName) {
    const cached = flairs.get(postName);
    if (cached && now() - cached.at < FLAIR_TTL_MS) return cached.flair;
    const [post] = await reddit.info([postName]);
    flairs.set(postName, { flair: post?.postFlair ?? null, at: now() });
    return post?.postFlair ?? null;
  }

  async function isRequired(item) {
    if (!settings.require || item.kind !== 'comment' || item.distinguished || moderator.isSkipped(item)) return false;
    const flair = await flairOf(item.postName);
    return typeof flair === 'string' && flair.trim().toLowerCase() === settings.require.postFlair.trim().toLowerCase();
  }

  function prune() {
    const names = Object.keys(state.items);
    if (names.length <= MAX_REMEMBERED) return;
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
        for (const item of [...posts, ...comments]) state.items[item.name] = { edited: item.edited, checkedAt: now() };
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
      try {
        const { acted } = await moderator.handle(item, { required: await isRequired(item) });
        if (acted) handled++;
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
