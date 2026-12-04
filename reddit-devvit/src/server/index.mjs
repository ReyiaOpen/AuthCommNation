// @ts-check
// Entry point of the Devvit server: receives Reddit's events as POSTed JSON.

import { createServer, getServerPort, reddit, redis, scheduler, settings } from '@devvit/web/server';

import { createApp } from '../app.mjs';
import { loadCore } from '../core-embedded.mjs';
import demoPolicy from '../generated/demo-policy.mjs';

const app = createApp({ reddit, redis, settings, scheduler, loadCore, demoPolicy });

/** @type {Record<string, (body: any) => Promise<object | void>>} */
const routes = {
  '/internal/triggers/comment': app.onComment,
  '/internal/triggers/post': app.onPost,
  '/internal/scheduler/recheck': app.onRecheck,
  '/internal/menu/self-check': app.selfCheck,
};

const server = createServer(async (request, response) => {
  const handler = routes[new URL(request.url ?? '/', 'http://localhost').pathname];
  const reply = (/** @type {number} */ status, /** @type {object} */ body) => {
    response.writeHead(status, { 'content-type': 'application/json' });
    response.end(JSON.stringify(body));
  };
  if (request.method !== 'POST' || !handler) return reply(404, { status: 'not found' });
  let result;
  try {
    const chunks = [];
    for await (const chunk of request) chunks.push(chunk);
    result = await handler(JSON.parse(Buffer.concat(chunks).toString('utf8') || '{}'));
  } catch (error) {
    // Answered as handled all the same: a failed check is retried by the app's own
    // schedule where that makes sense, and must not be redelivered in a loop.
    console.error(`Civic Proof: could not handle ${request.url}: ${error instanceof Error ? error.stack : error}`);
  }
  reply(200, result ?? {});
});

server.listen(getServerPort());
