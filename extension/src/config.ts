// Build-time configuration of this prototype.
//
// The trust policy (which issuers, keys and resolvers the extension accepts) is
// bundled with the build. A production extension would ship a policy published under
// a governed trust framework and update it through signed releases.

import policy from '../../config/demo-trust-policy.json';

export const TRUST_POLICY = policy;
export const TRUST_POLICY_JSON = JSON.stringify(policy);

/** The issuer the wallet enrolls with. Must be listed in the manifest's host permissions. */
export const ISSUER_URL = 'http://localhost:8787';

/** Resolvers queried for sealed proofs, in order. */
export const RESOLVERS: string[] = policy.resolvers.map((url) => url.replace(/\/+$/, ''));

/** Largest text, in UTF-16 code units, that the content script will consider. */
export const MAX_TEXT_LENGTH = 20_000;
