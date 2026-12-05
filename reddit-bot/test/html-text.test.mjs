import assert from 'node:assert/strict';
import { test } from 'node:test';

import { decodeEntities, htmlToText, unescapeMarkdown } from '../src/html-text.mjs';

// Canonical form as text-v1 would produce it, close enough for comparing extractions.
const squash = (text) => text.split('\n').map((line) => line.replace(/\s+/g, ' ').trim()).filter(Boolean).join('\n');

test('a comment as Reddit renders it', () => {
  const html = '<!-- SC_OFF --><div class="md"><p>I think Denmark needs a broader discussion about digital sovereignty.</p>\n\n<p>[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]</p>\n</div><!-- SC_ON -->';
  assert.equal(squash(htmlToText(html)), 'I think Denmark needs a broader discussion about digital sovereignty.\n[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA]');
});

test('blocks and <br> break lines; inline elements and source line breaks do not', () => {
  assert.equal(squash(htmlToText('<p>one<br/>two</p><p>three <strong>bold</strong> and <em>it</em><a href="https://example.org/x">link</a></p>')), 'one\ntwo\nthree bold and itlink');
  // A line break in the Markdown source inside one paragraph is shown as a space.
  assert.equal(squash(htmlToText('<p>first line\nsecond line</p>')), 'first line second line');
  assert.equal(squash(htmlToText('<blockquote>\n<p>quoted</p>\n</blockquote>\n\n<p>reply</p>')), 'quoted\nreply');
  assert.equal(squash(htmlToText('<ul>\n<li>a</li>\n<li>b</li>\n</ul><h2>t</h2><table><tr><td>x</td><td>y</td></tr></table>')), 'a\nb\nt\nx\ny');
});

test('pre-formatted text keeps its line breaks', () => {
  assert.equal(htmlToText('<pre><code>a\n  b\n</code></pre>'), '\na\n  b\n\n');
});

test('entities are decoded once, comments and scripts are dropped', () => {
  assert.equal(htmlToText('<p>Tom &amp; Jerry &lt;3 &quot;x&quot; &#39;y&#39; &#x1F600; &nbsp;</p>'), '\nTom & Jerry <3 "x" \'y\' \u{1F600}  \n');
  assert.equal(decodeEntities('&amp;lt; &unknown; &#0; &#xD800; &constructor;'), '&lt; &unknown; � � &constructor;');
  assert.equal(htmlToText('a<!-- hidden [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA] -->b<script>c</script><style>d</style>e'), 'abe');
  assert.equal(htmlToText('<img alt=":wave:" src="x.png"> hi <img src="y.png">'), ':wave: hi ');
});

test('malformed input never throws', () => {
  for (const html of ['<', '<<<>>>', '<p', 'a < b > c', '</p></div>', '<script>never closed', '&#99999999;', '<a href="x>y">z</a>', null, undefined, 42]) {
    assert.equal(typeof htmlToText(html), 'string');
  }
  assert.equal(htmlToText('<a href="x>y">z</a>'), 'z');
});

test('rich text editor escapes are removed from Markdown', () => {
  assert.equal(unescapeMarkdown('Hello\\. \\[cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA\\] 1\\-2 \\\\ a\\b'), 'Hello. [cp1:DK:7kF9mX2pQ8vL4sT6zR2AQA] 1-2 \\ a\\b');
});
