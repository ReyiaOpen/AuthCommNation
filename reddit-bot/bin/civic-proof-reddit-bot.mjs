#!/usr/bin/env node
// Runs the Civic Proof moderator bot.
//
//   civic-proof-reddit-bot [config.json] [--once] [--dry-run]
//
// Credentials come from the environment, never from the configuration file:
//   REDDIT_CLIENT_ID, REDDIT_CLIENT_SECRET, and either
//   REDDIT_USERNAME with REDDIT_PASSWORD, or REDDIT_REFRESH_TOKEN.
// Or, instead of all of those, REDDIT_ACCESS_TOKEN: a token obtained elsewhere,
// which the bot uses until it expires.

import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

import { createBot, fileStore } from '../src/bot.mjs';
import { createChecker } from '../src/checker.mjs';
import { loadCore } from '../src/core.mjs';
import { createReddit } from '../src/reddit.mjs';

const args = process.argv.slice(2);
const flags = new Set(args.filter((arg) => arg.startsWith('--')));
const configPath = resolve(args.find((arg) => !arg.startsWith('--')) ?? 'config.json');
const unknown = [...flags].filter((flag) => !['--once', '--dry-run', '--help'].includes(flag));
if (flags.has('--help') || unknown.length) {
  console.error('Usage: civic-proof-reddit-bot [config.json] [--once] [--dry-run]');
  process.exit(unknown.length ? 2 : 0);
}

function fail(message) {
  console.error(message);
  process.exit(1);
}

let config;
try {
  config = JSON.parse(readFileSync(configPath, 'utf8'));
} catch (error) {
  fail(`Could not read the configuration ${configPath}: ${error.message}\nCopy config.example.json to config.json and edit it.`);
}
const fromConfig = (path) => resolve(dirname(configPath), path);

const env = process.env;
if (!env.REDDIT_ACCESS_TOKEN) {
  const missing = ['REDDIT_CLIENT_ID', 'REDDIT_CLIENT_SECRET'].filter((name) => !env[name]);
  if (!env.REDDIT_REFRESH_TOKEN && !(env.REDDIT_USERNAME && env.REDDIT_PASSWORD)) missing.push('REDDIT_USERNAME and REDDIT_PASSWORD (or REDDIT_REFRESH_TOKEN)');
  if (missing.length) fail(`Missing credentials in the environment: ${missing.join(', ')} (or REDDIT_ACCESS_TOKEN alone)`);
}

let policy;
try {
  policy = JSON.parse(readFileSync(fromConfig(config.policy ?? '../config/demo-trust-policy.json'), 'utf8'));
} catch (error) {
  fail(`Could not read the trust policy: ${error.message}`);
}

const username = config.username ?? env.REDDIT_USERNAME;
const reddit = createReddit({
  clientId: env.REDDIT_CLIENT_ID,
  clientSecret: env.REDDIT_CLIENT_SECRET,
  username: env.REDDIT_USERNAME,
  password: env.REDDIT_PASSWORD,
  refreshToken: env.REDDIT_REFRESH_TOKEN,
  accessToken: env.REDDIT_ACCESS_TOKEN,
  userAgent: config.userAgent ?? `node:civic-proof-reddit-bot:0.1.0 (by /u/${username ?? 'unknown'})`,
});
const checker = createChecker({ core: await loadCore(), policy, resolvers: config.resolvers });
const bot = createBot({
  reddit,
  checker,
  config: { ...config, username, dryRun: config.dryRun || flags.has('--dry-run') },
  store: fileStore(fromConfig(config.stateFile ?? 'state.json')),
});

if (flags.has('--once')) {
  try {
    const { handled } = await bot.runOnce();
    console.info(`Handled ${handled} item(s).`);
  } catch (error) {
    fail(`The round failed: ${error.message}`);
  }
} else {
  const stop = new AbortController();
  for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => stop.abort());
  await bot.run(stop.signal);
}
