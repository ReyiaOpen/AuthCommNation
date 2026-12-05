// Turns a comment into numbers a program can compare: a 256-number vector for
// "how similar are these two comments", and a 64-bit fingerprint for "is this
// nearly the same text".
//
// Both are computed from the words alone, by fixed rules and integer hashing, so
// that anyone gets the same result from the same text on any machine. No model is
// involved. That makes them reproducible and checkable. It also means they see
// shared words, not shared meaning: see README.md for what that does and does not
// catch, and for how to plug in a language model instead.

/** Names the method, so that stored vectors can be told apart from later versions. */
export const METHOD = 'civic-proof/lexical-256/v1';
export const DIMS = 256;

const MARKER = /\[cp1:(?:[A-Z]{2}:)?[A-Za-z0-9_-]{22}\]/g;
const encoder = new TextEncoder();

/** The words of a text: markers removed, compatibility forms folded, lower case, letters and digits only. */
export function words(text) {
  return String(text).replace(MARKER, ' ').normalize('NFKC').toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];
}

/** 32-bit FNV-1a over the UTF-8 bytes. */
function hash32(feature) {
  let h = 0x811c9dc5;
  for (const byte of encoder.encode(feature)) {
    h ^= byte;
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

/** 64-bit FNV-1a over the UTF-8 bytes. */
function hash64(feature) {
  let h = 0xcbf29ce484222325n;
  for (const byte of encoder.encode(feature)) {
    h ^= BigInt(byte);
    h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return h;
}

/** What a text is made of, for the vector: its words, its word pairs, and pieces of its words. */
function* features(list) {
  for (let i = 0; i < list.length; i += 1) {
    yield [`w:${list[i]}`, 1];
    if (i + 1 < list.length) yield [`b:${list[i]} ${list[i + 1]}`, 1];
    // Four-letter pieces make inflected and misspelt forms of a word resemble each other.
    const letters = Array.from(`^${list[i]}$`);
    for (let j = 0; j + 4 <= letters.length; j += 1) yield [`c:${letters.slice(j, j + 4).join('')}`, 0.5];
  }
}

/**
 * The vector of a text: 256 numbers of length 1. Two texts that share many words
 * and phrases have vectors that point the same way.
 * @returns {Float64Array}
 */
export function vector(text) {
  const sums = new Float64Array(DIMS);
  for (const [feature, weight] of features(words(text))) {
    const h = hash32(feature);
    sums[h % DIMS] += (h >>> 16) & 1 ? weight : -weight;
  }
  let length = 0;
  for (let i = 0; i < DIMS; i += 1) {
    // A square root keeps a word used ten times from counting ten times as much.
    sums[i] = Math.sign(sums[i]) * Math.sqrt(Math.abs(sums[i]));
    length += sums[i] * sums[i];
  }
  length = Math.sqrt(length);
  if (length > 0) for (let i = 0; i < DIMS; i += 1) sums[i] /= length;
  return sums;
}

/** How alike two vectors are: 1 for the same direction, 0 for nothing in common. */
export function cosine(a, b) {
  let dot = 0, lengthA = 0, lengthB = 0;
  for (let i = 0; i < a.length; i += 1) {
    dot += a[i] * b[i];
    lengthA += a[i] * a[i];
    lengthB += b[i] * b[i];
  }
  return lengthA && lengthB ? dot / Math.sqrt(lengthA * lengthB) : 0;
}

/** A vector as 256 bytes of base64, for storing or handing to another program. */
export function pack(vec) {
  const bytes = new Uint8Array(Int8Array.from(vec, (x) => Math.max(-127, Math.min(127, Math.round(x * 127)))).buffer);
  return btoa(String.fromCharCode(...bytes));
}

/** The reverse of {@link pack}. */
export function unpack(base64) {
  const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
  return Float64Array.from(new Int8Array(bytes.buffer), (x) => x / 127);
}

/** A short, fixed stand-in for a string, for remembering that it was seen without keeping it. */
export function key(text) {
  return hash64(String(text)).toString(16).padStart(16, '0');
}

/**
 * A 64-bit fingerprint of a text, as 16 hex digits. Texts that differ by a few
 * words have fingerprints that differ in a few bits.
 */
export function fingerprint(text) {
  const list = words(text);
  // Each word and each pair of neighbouring words votes on every bit.
  const parts = [...list, ...list.slice(1).map((word, i) => `${list[i]} ${word}`)];
  const votes = new Int32Array(64);
  for (const part of parts) {
    const h = hash64(part);
    for (let bit = 0; bit < 64; bit += 1) votes[bit] += (h >> BigInt(bit)) & 1n ? 1 : -1;
  }
  let out = 0n;
  for (let bit = 0; bit < 64; bit += 1) if (votes[bit] > 0) out |= 1n << BigInt(bit);
  return out.toString(16).padStart(16, '0');
}

/** In how many of their 64 bits two fingerprints differ. */
export function distance(a, b) {
  let x = BigInt(`0x${a}`) ^ BigInt(`0x${b}`), count = 0;
  for (; x; x &= x - 1n) count += 1;
  return count;
}
