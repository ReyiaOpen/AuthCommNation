// Decides what the bot does about one post or comment, and what it says.
//
// Two rules shape everything here.
//
// The bot never repeats a user's text. Its replies are distinguished as a
// moderator's, so anything quoted would carry the moderators' voice, including
// links, mentions and formatting a user chose. It states what was covered by
// counting words instead.
//
// A missing or unreachable proof says nothing against a message. Only a marker
// that demonstrably does not match its text is ever reported or removed, and an
// outage never is.

export const DEFAULTS = Object.freeze({
  pollSeconds: 30,
  reply: { verified: true, mismatch: true },
  report: { mismatch: true },
  remove: { mismatch: false },
  require: null, // { postFlair: "Verified only", action: "remove" | "report", reply: true }
  dailyLimit: 0, // signed messages one pseudonym may post here per day; 0 for no limit
  overLimit: 'report', // or "remove"
  similarAlert: 0, // tell the moderators when this many comments say much the same thing; 0 for never
  similarThreshold: 0.5, // how alike comments have to be to count as saying the same thing
  similarHours: 24, // a group of similar comments is forgotten when nothing joined it for this long
  exempt: ['AutoModerator'],
  distinguish: true,
  backfill: false,
  infoUrl: null,
  dryRun: false,
});

/** Fills in defaults, one level deep. */
export function withDefaults(config) {
  const settings = { ...DEFAULTS, ...config };
  for (const key of ['reply', 'report', 'remove']) settings[key] = { ...DEFAULTS[key], ...config[key] };
  if (settings.require) settings.require = { action: 'remove', reply: true, ...settings.require };
  return settings;
}

const RETRY_REASONS = new Set(['resolver_unreachable', 'proof_unreadable']);

/**
 * Sorts a check into what it means for moderation:
 * `verified`, `mismatch` (demonstrably not the signed text), `unconfirmed` (a signature
 * matches, but not in a form readers are sure to see), `unclear` (formatted text that
 * could not be matched either way), `lapsed`, `retry` or `unavailable`.
 */
export function classify({ result, unconfirmed, unclear }) {
  if (unconfirmed) return 'unconfirmed';
  if (unclear) return 'unclear';
  if (result.status === 'verified') return 'verified';
  if (result.status === 'invalid') return 'mismatch';
  if (result.status === 'expired' || result.status === 'revoked') return 'lapsed';
  return RETRY_REASONS.has(result.reason) ? 'retry' : 'unavailable';
}

const words = (n) => `${n} ${n === 1 ? 'word' : 'words'}`;
const nth = (n) => `${n}${n % 100 >= 11 && n % 100 <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th')}`;

/** What a verified reply adds about the pseudonym's day: its count here, or why it is not counted. */
function pseudonymNote(segment, settings) {
  if (segment.staleDate) return ` It was signed on ${segment.result.signed_on}, not on the day it was posted, so it does not count as one of today's.`;
  if (!segment.ordinal || (segment.ordinal === 1 && !settings.dailyLimit)) return '';
  const count = ` It is this pseudonym's ${nth(segment.ordinal)} signed message here today.`;
  return segment.overLimit ? `${count} That is over this community's limit of ${settings.dailyLimit} a day.` : count;
}
const ORDINALS = ['First', 'Second', 'Third', 'Fourth', 'Fifth', 'Sixth', 'Seventh', 'Eighth', 'Ninth', 'Tenth'];

function verdict(segment, which, settings) {
  const { result } = segment;
  switch (classify(segment)) {
    case 'verified': {
      const issuer = result.demo_issuer ? ' (demo issuer)' : '';
      // Credentials last a month, so for any older message this is the normal case.
      const since = result.reason === 'ok_historical' ? ` The proof was recorded on ${result.stored_on}, while its credential was valid.` : '';
      return `**Verified:** ${result.claim_label}${issuer}. The ${words(segment.words)} before ${which} are exactly what a credential holder signed.${since}${pseudonymNote(segment, settings)}`;
    }
    case 'unconfirmed':
      return `**Not confirmed as displayed.** ${capitalize(which)} matches this text, but the text contains formatting, and this check cannot be certain how Reddit displays it. Signing plain paragraphs without formatting avoids this.`;
    case 'unclear':
      return `**Could not be matched.** The text before ${which} contains formatting this check cannot follow, and it did not match what was signed. This is not a finding that the text was altered.`;
    case 'mismatch':
      if (result.reason === 'content_mismatch') {
        return `**Does not match.** The text before ${which} is not the text that was signed. It may have been edited after signing, or the marker may have been copied from another message. This check cannot tell which, or by whom.`;
      }
      return `**Not valid.** The proof behind ${which} does not verify.`;
    case 'lapsed':
      return result.status === 'revoked'
        ? `**Revoked.** The proof behind ${which} matches the text, but the issuer's key has been revoked.`
        : `**Expired.** The proof behind ${which} matches the text, but its credential has expired and no record shows that the proof existed in time.`;
    default:
      return result.reason === 'proof_withdrawn'
        ? `**Withdrawn.** The signer withdrew the proof behind ${which}. That says nothing against the text.`
        : `**Could not be checked.** No proof is available for ${which} right now. That says nothing against the text.`;
  }
}

const capitalize = (text) => text[0].toUpperCase() + text.slice(1);

/** The reply the bot posts under a checked post or comment. */
export function replyText(check, settings) {
  const { segments, unsignedWords } = check;
  const classes = segments.map(classify);
  const lines = [];
  if (segments.length === 1) {
    lines.push(`**Civic Proof** · ${verdict(segments[0], 'the marker', settings)}`);
  } else {
    lines.push(`**Civic Proof** · ${segments.length} markers checked`);
    lines.push(segments.map((segment, i) => `${i + 1}. ${verdict(segment, `the ${(ORDINALS[i] ?? `${i + 1}th`).toLowerCase()} marker`, settings)}`).join('\n'));
  }
  const notes = [];
  if (classes.includes('verified')) notes.push('A verified marker does not show who posted the text, or that it is true.');
  if (unsignedWords > 0) notes.push(`The ${words(unsignedWords)} after the last marker are not covered by any proof.`);
  if (segments.some((segment) => segment.result.demo_issuer)) notes.push('Demo credentials prove nothing about a real person.');
  if (notes.length) lines.push(notes.join(' '));
  lines.push(`*Automated check.*${settings.infoUrl ? ` [How this works](${settings.infoUrl})` : ''}`);
  return lines.join('\n\n');
}

/**
 * What the moderators are told when many comments say much the same thing. It
 * describes a pattern and blames nobody: people do agree with each other.
 * @param {{ size: number, signed: number, unsigned: number, people: number }} seen
 */
export function similarReport(seen) {
  const people = `${seen.people} ${seen.people === 1 ? 'person' : 'people'}`;
  const signed = seen.signed ? `${seen.signed} signed by up to ${people}` : 'none signed';
  return `Civic Proof: ${seen.size} similar comments (${signed}, ${seen.unsigned} not signed)`;
}

/** The notice left when a comment is removed from a thread that accepts only signed comments. */
export function requiredNotice(settings) {
  return [
    '**Civic Proof** · This thread accepts only signed comments.',
    'A comment here needs a verified Civic Proof marker at its end, covering all of its text and signed today. This one was set aside automatically. Nothing is wrong with unsigned comments elsewhere in this community.',
    `*Automated check.*${settings.infoUrl ? ` [How this works](${settings.infoUrl})` : ''}`,
  ].join('\n\n');
}

/**
 * @param {object} input
 * @param {import('./checker.mjs').ItemCheck} input.check
 * @param {object} input.settings   Configuration with defaults applied.
 * @param {boolean} input.required  True for a comment in a thread that accepts only signed comments.
 * @param {object} [input.previous] What the bot recorded about this item before.
 */
export function decide({ check, settings, required, previous }) {
  const classes = check.segments.map(classify);
  const has = (kind) => classes.includes(kind);
  const decision = {
    replyText: null,
    report: null,
    remove: false,
    retry: has('retry'),
    signature: JSON.stringify([check.segments.map((s) => [s.result.reason, s.unconfirmed, s.unclear, s.words, s.ordinal, s.overLimit, s.staleDate]), check.unsignedWords, required]),
  };

  if (has('mismatch')) {
    if (settings.report.mismatch) decision.report = 'Civic Proof: a marker does not match the text before it';
    if (settings.remove.mismatch) decision.remove = true;
  } else if (has('unclear') && settings.report.mismatch) {
    // Not a finding, but worth a moderator's glance: formatting must not be a way around the check.
    decision.report = 'Civic Proof: a marker could not be matched to formatted text';
  }
  if (check.segments.some((segment) => segment.overLimit)) {
    // A pseudonym past the community's daily limit: genuine, but more than its share.
    decision.report ??= `Civic Proof: pseudonym over the daily limit of ${settings.dailyLimit} signed messages`;
    if (settings.overLimit === 'remove') decision.remove = true;
  }
  const worthSaying = (settings.reply.verified && has('verified')) || (settings.reply.mismatch && (has('mismatch') || has('unconfirmed') || has('unclear')));
  // Once the bot has replied, it keeps that reply truthful as things change.
  if (check.segments.length && (worthSaying || previous?.replyName)) decision.replyText = replyText(check, settings);

  if (required) {
    // Signed today, by a pseudonym within its limit, covering the whole comment.
    const fresh = check.segments.every((segment) => !segment.staleDate && !segment.overLimit);
    const compliant = check.segments.length > 0 && classes.every((kind) => kind === 'verified') && check.unsignedWords === 0 && fresh;
    // During an outage the comment is left alone and checked again later.
    const undecided = has('retry') && !has('mismatch');
    if (!compliant && !undecided) {
      if (settings.require.action === 'remove') decision.remove = true;
      else decision.report = 'Civic Proof: comment without a verified marker in a signed-only thread';
      if (settings.require.reply) decision.replyText = requiredNotice(settings);
    }
  }
  return decision;
}
