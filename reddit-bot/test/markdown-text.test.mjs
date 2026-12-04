import assert from 'node:assert/strict';
import { test } from 'node:test';

import { markdownToText } from '../src/markdown-text.mjs';

const exact = (markdown, text) => assert.deepEqual(markdownToText(markdown), { text, exact: true }, JSON.stringify(markdown));
const inexact = (markdown, text) => {
  const got = markdownToText(markdown);
  assert.equal(got.exact, false, JSON.stringify(markdown));
  if (text !== undefined) assert.equal(got.text, text, JSON.stringify(markdown));
};

test('plain text as the rich text editor stores it is read exactly', () => {
  exact('I think Denmark needs a broader discussion\\.', 'I think Denmark needs a broader discussion.');
  exact('First paragraph\\.\n\nSecond paragraph\\.', 'First paragraph.\n\nSecond paragraph.');
  exact('1\\. not a list\n\n\\# not a heading\n\n\\- not a bullet\n\n\\> not a quote', '1. not a list\n\n# not a heading\n\n- not a bullet\n\n> not a quote');
  exact('\\*stars\\* and \\_underscores\\_ and \\`ticks\\` and \\[brackets\\]\\(parens\\) \\\\', '*stars* and _underscores_ and `ticks` and [brackets](parens) \\');
  exact('snake_case_name, 2 < 3, a ~ b, 50% & more, R&D; done', 'snake_case_name, 2 < 3, a ~ b, 50% & more, R&D; done');
  exact('See [cp1:broken] and u/someone in r/denmark at https://example.org/a_b?c=d', 'See [cp1:broken] and u/someone in r/denmark at https://example.org/a_b?c=d');
  exact('', '');
  exact('   \n\n \t ', '');
});

test('line breaks: a blank line ends a paragraph, a bare line break is a space, a hard break is a line', () => {
  exact('one\ntwo', 'one two');
  exact('one  \ntwo', 'one\ntwo');
  exact('one\\\ntwo', 'one\ntwo');
  exact('one\\\\\ntwo', 'one\\ two');
  exact('one\r\n\r\ntwo\r\nthree', 'one\n\ntwo three');
  exact('  indented a little\n\n\n\nafter several blank lines  ', 'indented a little\n\nafter several blank lines');
});

test('a quotation is read as its text', () => {
  exact('> quoted line\n> second line\n\nreply', 'quoted line second line\n\nreply');
  exact('>quoted\n>\n>still quoted\n\n> > nested', 'quoted\n\nstill quoted\n\nnested');
});

test('anything that changes how text is displayed is read, but not as exact', () => {
  inexact('I **really** agree', 'I really agree');
  inexact('I *really* agree and _so_ does she', 'I really agree and so does she');
  inexact('a [link](https://example.org/x) here', 'a link here');
  inexact('some `code` here', 'some code here');
  inexact('gone ~~struck~~', 'gone struck');
  inexact('x^2', 'x2');
  inexact('Tom &amp; Jerry &#x200B;', 'Tom & Jerry ​');
  for (const markdown of [
    '# Heading', '- item', '* item', '+ item', '1. item', '2) item', '```\ncode\n```', '    indented code', '\tindented code',
    '---', '* * *', 'Title\n=====', 'a | b\n--|--\n1 | 2', '>!spoiler!<', '![image](https://example.org/x.png)', '<b>html</b>',
    '<https://example.org>', '[text][ref]', '[ref]: https://example.org',
  ]) {
    inexact(markdown);
  }
});

test('never throws', () => {
  for (const input of [null, undefined, 42, '\\', '[', '[](', '&#;', '&#99999999;', '>'.repeat(50), '*'.repeat(1000), '\u0000\ud800']) {
    const { text, exact: isExact } = markdownToText(input);
    assert.equal(typeof text, 'string');
    assert.equal(typeof isExact, 'boolean');
  }
});
