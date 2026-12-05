// Turns the HTML Reddit renders for a post or comment into the text a reader sees.
//
// A marker authenticates displayed text, so the bot has to check what Reddit shows,
// not the Markdown that was typed. This follows the same rules as the browser
// extension's DOM walker (extension/src/dom-text.ts): block elements and <br> are
// line breaks, white space outside <pre> collapses to spaces, images contribute
// their alt text, comments and scripts contribute nothing.
//
// It does not have to be exact. The result is canonicalized and compared against a
// signed digest, so an imperfect extraction can only make a genuine message fail to
// verify. It can never make an altered one pass.

const BLOCK = new Set([
  'address', 'article', 'aside', 'blockquote', 'dd', 'details', 'div', 'dl', 'dt', 'fieldset', 'figcaption', 'figure',
  'footer', 'form', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'hr', 'li', 'main', 'nav', 'ol', 'p', 'pre', 'section',
  'summary', 'table', 'tbody', 'td', 'tfoot', 'th', 'thead', 'tr', 'ul',
]);
const SKIPPED = new Set(['script', 'style', 'noscript', 'template', 'textarea', 'select', 'iframe', 'object', 'canvas', 'video', 'audio']);
const NAMED = new Map([['amp', '&'], ['lt', '<'], ['gt', '>'], ['quot', '"'], ['apos', "'"], ['nbsp', ' ']]);

/** Decodes numeric character references and the handful of named ones Reddit emits. */
export function decodeEntities(text) {
  return text.replace(/&(#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[a-zA-Z][a-zA-Z0-9]{1,31});/g, (whole, ref) => {
    if (ref[0] !== '#') return NAMED.get(ref) ?? whole;
    const code = /^#[xX]/.test(ref) ? parseInt(ref.slice(2), 16) : parseInt(ref.slice(1), 10);
    if (code === 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) return '�';
    return String.fromCodePoint(code);
  });
}

const TOKEN = /<!--[\s\S]*?-->|<(\/?)([a-zA-Z][a-zA-Z0-9]*)((?:[^>"']|"[^"]*"|'[^']*')*)>|([^<]+)|(<)/g;
const ALT = /\balt\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/i;

/** Returns the rendered text of an HTML fragment. */
export function htmlToText(html) {
  let text = '';
  let skipping = 0; // depth inside an element whose content is never displayed
  let preformatted = 0; // depth inside <pre>
  for (const [, closing, rawName, attributes, chars, strayBracket] of String(html).matchAll(TOKEN)) {
    if (rawName) {
      const name = rawName.toLowerCase();
      if (SKIPPED.has(name)) {
        skipping = Math.max(0, skipping + (closing ? -1 : 1));
        continue;
      }
      if (skipping) continue;
      if (name === 'br') text += '\n';
      else if (name === 'img' && !closing) text += decodeEntities(ALT.exec(attributes)?.slice(1).find((v) => v !== undefined) ?? '');
      else if (BLOCK.has(name)) text += '\n';
      if (name === 'pre') preformatted = Math.max(0, preformatted + (closing ? -1 : 1));
    } else if (!skipping && (chars !== undefined || strayBracket)) {
      const decoded = decodeEntities(chars ?? '<');
      // Outside of pre-formatted text, line breaks in the source are rendered as spaces.
      text += preformatted ? decoded : decoded.replace(/[\t\n\r\f]+/g, ' ');
    }
  }
  return text;
}

/**
 * Removes Markdown backslash escapes, giving the text roughly as it was typed.
 * Reddit's rich text editor escapes brackets and other punctuation when it stores
 * a comment, so a marker appears as `\[cp1:…\]` in the Markdown source.
 */
export function unescapeMarkdown(markdown) {
  return String(markdown).replace(/\\([!-/:-@[-`{-~])/g, '$1');
}
