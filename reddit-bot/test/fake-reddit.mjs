// A local stand-in for the parts of Reddit's API the bot uses. It serves listings
// from memory and records every change the bot asks for.
//
// It imitates the shapes documented for Reddit's API. It is not Reddit: passing
// tests against it show the bot's logic, not that reddit.com will accept its calls.

import http from 'node:http';

const escapeHtml = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** Renders plain paragraphs the way Reddit renders a comment typed in its rich text editor. */
export function renderParagraphs(text) {
  const paragraphs = text.trim().split(/\n{2,}/).map((p) => `<p>${escapeHtml(p).replace(/\n/g, '<br/>\n')}</p>`);
  return `<!-- SC_OFF --><div class="md">${paragraphs.join('\n\n')}\n</div><!-- SC_ON -->`;
}

/** The Markdown Reddit's rich text editor stores for plain text: punctuation escaped. */
export const richTextMarkdown = (text) => text.replace(/([\\`*_{}[\]()#+\-.!~>])/g, '\\$1');

export async function startFakeReddit() {
  const things = new Map();
  const fake = {
    posts: [], comments: [], edited: [], calls: [], tokenRequests: 0, editedForbidden: false, blocked: false, url: '',
    /** When new content is "posted", in seconds since 1970. */
    clock: Math.floor(Date.now() / 1000),
    /** Calls of one kind, e.g. `changes('comment')`. */
    changes: (kind) => fake.calls.filter((call) => call.kind === kind),
    addPost({ name, text = '', flair = null, author = 'poster' }) {
      const thing = { kind: 't3', data: { name, author, subreddit: 'test', created_utc: fake.clock, selftext: richTextMarkdown(text), selftext_html: text ? renderParagraphs(text) : null, link_flair_text: flair, edited: false } };
      things.set(name, thing);
      fake.posts.unshift(thing);
    },
    /** `text` is typed in the rich text editor unless `markdown` and `html` are given. */
    addComment({ name, text, markdown, html, post = 't3_post1', author = 'someone', distinguished = null }) {
      const data = { name, author, subreddit: 'test', created_utc: fake.clock, link_id: post, edited: false, distinguished, body: markdown ?? richTextMarkdown(text), body_html: html ?? renderParagraphs(text) };
      const thing = { kind: 't1', data };
      things.set(name, thing);
      fake.comments.unshift(thing);
    },
    editComment(name, text, when = 1_800_000_000) {
      const thing = things.get(name);
      Object.assign(thing.data, { body: richTextMarkdown(text), body_html: renderParagraphs(text), edited: when });
      fake.edited.unshift(thing);
    },
  };

  const listing = (children) => ({ kind: 'Listing', data: { after: null, before: null, children } });
  let botComments = 0;

  const server = http.createServer(async (request, response) => {
    const url = new URL(request.url, 'http://fake');
    const chunks = [];
    for await (const chunk of request) chunks.push(chunk);
    const form = Object.fromEntries(new URLSearchParams(Buffer.concat(chunks).toString()));
    const send = (status, body) => {
      response.writeHead(status, { 'content-type': 'application/json', 'x-ratelimit-remaining': '90', 'x-ratelimit-reset': '30' });
      response.end(JSON.stringify(body));
    };
    if (!request.headers['user-agent']) return send(429, { message: 'Too Many Requests' });
    if (fake.blocked) {
      // What reddit.com returned from a cloud network during development: its own block page.
      response.writeHead(403, 'Blocked', { 'content-type': 'text/html' });
      return response.end('<!doctype html><html><head><title>Blocked</title></head><body>Your request has been blocked due to a network policy.</body></html>');
    }
    if (url.pathname === '/api/v1/access_token') {
      fake.tokenRequests++;
      if (!/^Basic /.test(request.headers.authorization ?? '') || !form.grant_type) return send(401, { error: 'invalid_grant' });
      return send(200, { access_token: 'token-1', token_type: 'bearer', expires_in: 3600, scope: '*' });
    }
    if (request.headers.authorization !== 'bearer token-1') return send(401, { message: 'Unauthorized' });

    if (request.method === 'GET') {
      if (url.searchParams.get('raw_json') !== '1') return send(400, { message: 'the bot must ask for raw_json=1' });
      if (/^\/r\/[\w+]+\/comments$/.test(url.pathname)) return send(200, listing(fake.comments.slice(0, 100)));
      if (/^\/r\/[\w+]+\/new$/.test(url.pathname)) return send(200, listing(fake.posts.slice(0, 100)));
      if (/^\/r\/[\w+]+\/about\/edited$/.test(url.pathname)) return fake.editedForbidden ? send(403, { message: 'Forbidden' }) : send(200, listing(fake.edited.slice(0, 100)));
      if (url.pathname === '/api/info') return send(200, listing(url.searchParams.get('id').split(',').map((name) => things.get(name)).filter(Boolean)));
      return send(404, { message: 'Not Found' });
    }

    const kind = url.pathname.replace('/api/', '');
    if (!['comment', 'editusertext', 'distinguish', 'remove', 'report', 'del'].includes(kind) || form.api_type !== 'json') return send(404, { message: 'Not Found' });
    const call = { kind, ...form };
    fake.calls.push(call);
    if (kind === 'comment') {
      if (!things.has(form.thing_id)) return send(200, { json: { errors: [['DELETED_COMMENT', 'that comment has been deleted', 'parent']] } });
      call.name = `t1_bot${++botComments}`;
      things.set(call.name, { kind: 't1', data: { name: call.name, author: 'civicproofbot', subreddit: 'test', link_id: 't3_post1', body: form.text, body_html: '', edited: false } });
      return send(200, { json: { errors: [], data: { things: [{ kind: 't1', data: { name: call.name } }] } } });
    }
    return send(200, { json: { errors: [] } });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  fake.url = `http://127.0.0.1:${server.address().port}`;
  fake.close = () => new Promise((resolve) => server.close(resolve));
  return fake;
}
