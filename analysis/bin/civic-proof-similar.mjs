#!/usr/bin/env node
// Groups similar comments and counts the signed people behind each group.
//
//   civic-proof-similar comments.json            a report in plain words
//   civic-proof-similar --json comments.json     the report as JSON
//   civic-proof-similar --export comments.json   one line per comment with its fingerprint and vector
//
// The input is a JSON array, or one JSON object per line, of comments:
//   { "id": "c1", "text": "...", "signed": true, "marker": "[cp1:DK:...]", "tag": "...", "day": "2026-12-05" }
// Only id and text are required. With no file the input is read from standard input.

import { readFileSync } from 'node:fs';
import { analyse, exportRecords, summarise, DEFAULT_THRESHOLD } from '../src/cluster.mjs';

const args = process.argv.slice(2);
const take = (flag) => { const i = args.indexOf(flag); return i < 0 ? undefined : args.splice(i, 2)[1]; };
const has = (flag) => { const i = args.indexOf(flag); if (i >= 0) args.splice(i, 1); return i >= 0; };

if (has('--help') || has('-h')) {
  console.log(readFileSync(new URL(import.meta.url), 'utf8').split('\n').slice(1, 11).map((line) => line.replace(/^\/\/ ?/, '')).join('\n'));
  process.exit(0);
}
const asJson = has('--json'), asExport = has('--export');
const threshold = Number(take('--threshold') ?? DEFAULT_THRESHOLD);
const vectorFile = take('--vectors'), method = take('--method');

function read(path) {
  const raw = readFileSync(path ?? 0, 'utf8').trim();
  return raw.startsWith('[') ? JSON.parse(raw) : raw.split('\n').filter(Boolean).map((line) => JSON.parse(line));
}

try {
  if (!(threshold > 0 && threshold <= 1)) throw new Error('--threshold takes a number above 0 and at most 1');
  const comments = read(args[0]);
  for (const c of comments) if (typeof c.id !== 'string' || typeof c.text !== 'string') throw new Error('every comment needs an "id" and a "text"');
  if (asExport) {
    for (const record of exportRecords(comments)) console.log(JSON.stringify(record));
  } else {
    // Vectors made elsewhere, for example by a language model: { "id": "c1", "vector": [ ... ] } per line.
    const vectors = vectorFile ? new Map(read(vectorFile).map((v) => [v.id, v.vector])) : undefined;
    const report = analyse(comments, { threshold, vectors, method });
    console.log(asJson ? JSON.stringify(report, null, 2) : summarise(report));
  }
} catch (error) {
  console.error(`error: ${error.message}`);
  process.exit(2);
}
