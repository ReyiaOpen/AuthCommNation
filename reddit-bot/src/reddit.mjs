// A small client for the parts of Reddit's API the bot uses.
//
// Written from Reddit's API documentation. It has been exercised against a local
// stand-in (test/fake-reddit.mjs), not against reddit.com.

export class RedditError extends Error {
  constructor(message, status) {
    super(message);
    this.name = 'RedditError';
    this.status = status;
  }
}

const SUBREDDIT = /^[A-Za-z0-9_]{2,21}$/;
const FULLNAME = /^t[1-6]_[a-z0-9]{1,13}$/;

/** Reduces one listing entry to what the bot needs. */
function toItem({ kind, data }) {
  const comment = kind === 't1';
  return {
    name: data.name,
    kind: comment ? 'comment' : 'post',
    author: data.author ?? '[deleted]',
    subreddit: data.subreddit,
    html: (comment ? data.body_html : data.selftext_html) ?? '',
    markdown: (comment ? data.body : data.selftext) ?? '',
    edited: data.edited || false,
    created: typeof data.created_utc === 'number' ? data.created_utc * 1000 : undefined,
    postName: comment ? data.link_id : data.name,
    postFlair: comment ? undefined : (data.link_flair_text ?? null),
    distinguished: data.distinguished ?? null,
    removed: Boolean(data.removed || data.banned_by || data.removed_by_category),
  };
}

/**
 * @param {object} options
 * @param {string} options.clientId       Of a "script" app created by the bot account.
 * @param {string} options.clientSecret
 * @param {string} [options.username]     With `password`, for the password grant.
 * @param {string} [options.password]
 * @param {string} [options.refreshToken] Alternative to username and password.
 * @param {string} [options.accessToken]  A token obtained elsewhere. The client then never signs in itself.
 * @param {string} options.userAgent      Reddit requires a descriptive, unique one.
 */
export function createReddit({
  clientId, clientSecret, username, password, refreshToken, accessToken, userAgent,
  apiBase = 'https://oauth.reddit.com', tokenUrl = 'https://www.reddit.com/api/v1/access_token',
  fetchImpl = fetch, sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
}) {
  let token = accessToken ?? null;
  let tokenExpires = accessToken ? Infinity : 0;
  let waitUntil = 0;

  /** A network failure, said plainly. */
  const send = (url, init) =>
    fetchImpl(url, init).catch((error) => {
      throw new RedditError(`Could not reach Reddit at ${new URL(url).host} (${error.cause?.code ?? error.cause?.message ?? error.message})`, 0);
    });

  async function authenticate() {
    const grant = refreshToken ? { grant_type: 'refresh_token', refresh_token: refreshToken } : { grant_type: 'password', username, password };
    const response = await send(tokenUrl, {
      method: 'POST',
      headers: {
        authorization: `Basic ${Buffer.from(`${clientId}:${clientSecret}`).toString('base64')}`,
        'content-type': 'application/x-www-form-urlencoded',
        'user-agent': userAgent,
      },
      body: new URLSearchParams(grant),
    });
    const data = await response.json().catch(() => ({}));
    if (!response.ok || !data.access_token) {
      throw new RedditError(`Reddit sign-in failed (${response.status}${data.error ? `, ${data.error}` : ''}). Check the app credentials and the bot account.`, response.status);
    }
    token = data.access_token;
    tokenExpires = Date.now() + (Number(data.expires_in) || 3600) * 1000 - 60_000;
  }

  async function request(method, path, params = {}) {
    for (let attempt = 0; ; attempt++) {
      if (!token || Date.now() >= tokenExpires) await authenticate();
      if (waitUntil > Date.now()) await sleep(waitUntil - Date.now());
      const url = new URL(path, apiBase);
      const init = { method, headers: { authorization: `bearer ${token}`, 'user-agent': userAgent } };
      if (method === 'GET') {
        for (const [key, value] of Object.entries({ raw_json: 1, ...params })) url.searchParams.set(key, String(value));
      } else {
        init.headers['content-type'] = 'application/x-www-form-urlencoded';
        init.body = new URLSearchParams({ api_type: 'json', raw_json: '1', ...params });
      }
      const response = await send(url, init);
      // Reddit reports the remaining budget on every response. Stay inside it.
      const reset = Number(response.headers.get('x-ratelimit-reset'));
      if (response.headers.has('x-ratelimit-remaining') && Number(response.headers.get('x-ratelimit-remaining')) < 2 && reset > 0) {
        waitUntil = Date.now() + reset * 1000;
      }
      if (response.status === 401 && accessToken) throw new RedditError('Reddit rejected the access token. It may have expired: get a new one.', 401);
      if (response.status === 401 && attempt === 0) {
        token = null;
        continue;
      }
      if (response.status === 429 && attempt < 2) {
        waitUntil = Date.now() + (Number(response.headers.get('retry-after')) || reset || 60) * 1000;
        continue;
      }
      if (response.status === 403 && /text\/html/.test(response.headers.get('content-type') ?? '')) {
        // Reddit's own "blocked due to a network policy" page, not an API answer.
        throw new RedditError('Reddit blocked the request before looking at it. It does this to networks it does not accept (many cloud hosts), and to requests without a valid token or a descriptive User-Agent. Try from another network.', 403);
      }
      if (!response.ok) throw new RedditError(`${method} ${path} failed with status ${response.status}`, response.status);
      const data = await response.json();
      const errors = data?.json?.errors;
      if (Array.isArray(errors) && errors.length) throw new RedditError(`${method} ${path}: ${errors.map((e) => [].concat(e).join(' ')).join('; ')}`, 400);
      return data;
    }
  }

  const listing = async (path, params) => (await request('GET', path, { limit: 100, ...params })).data.children.filter((c) => c.kind === 't1' || c.kind === 't3').map(toItem);
  const joined = (subreddits) => {
    for (const name of subreddits) if (!SUBREDDIT.test(name)) throw new RedditError(`Not a subreddit name: ${JSON.stringify(name)}`, 400);
    return subreddits.join('+');
  };
  const checked = (name) => {
    if (!FULLNAME.test(name)) throw new RedditError(`Not a Reddit fullname: ${JSON.stringify(name)}`, 400);
    return name;
  };

  return {
    /** The newest comments, newest first. */
    newComments: (subreddits) => listing(`/r/${joined(subreddits)}/comments`),
    /** The newest posts, newest first. */
    newPosts: (subreddits) => listing(`/r/${joined(subreddits)}/new`),
    /** Recently edited posts and comments. Needs moderator access. */
    edited: (subreddits) => listing(`/r/${joined(subreddits)}/about/edited`),
    /** Posts and comments by fullname, at most 100. */
    info: (names) => (names.length ? listing('/api/info', { id: names.map(checked).join(',') }) : Promise.resolve([])),
    /** Posts a comment under a post or comment and returns the new comment's fullname. */
    async reply(parent, text) {
      const data = await request('POST', '/api/comment', { thing_id: checked(parent), text });
      return data?.json?.data?.things?.[0]?.data?.name ?? null;
    },
    editText: (name, text) => request('POST', '/api/editusertext', { thing_id: checked(name), text }),
    distinguish: (name) => request('POST', '/api/distinguish', { id: checked(name), how: 'yes' }),
    remove: (name) => request('POST', '/api/remove', { id: checked(name), spam: 'false' }),
    report: (name, reason) => request('POST', '/api/report', { thing_id: checked(name), reason: reason.slice(0, 100) }),
    delete: (name) => request('POST', '/api/del', { id: checked(name) }),
  };
}
