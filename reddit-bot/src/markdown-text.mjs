// Works out the text Reddit displays for a piece of Markdown, when it can be sure.
//
// On Reddit's Devvit platform an app receives a comment's Markdown source and not
// the rendered HTML. A marker covers displayed text, so the source has to be turned
// into what a reader sees. Rendering Markdown exactly as Reddit does is not
// something a second implementation can promise, so this module does not try.
//
// It understands a small, common subset precisely: paragraphs, line breaks,
// quotations and backslash escapes. That is everything Reddit's rich text editor
// produces for plain text. For anything else (emphasis, links, lists, code, tables,
// entities) it still returns its best reading of the text, but reports
// `exact: false`, and callers must not call such text verified.

const ESCAPABLE = /[!-/:-@[-`{-~]/;
const ENTITY = /^&(?:#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[a-zA-Z][a-zA-Z0-9]{1,31});/;
const NAMED = new Map([['amp', '&'], ['lt', '<'], ['gt', '>'], ['quot', '"'], ['apos', "'"], ['nbsp', ' ']]);

function decodeEntity(entity) {
  const ref = entity.slice(1, -1);
  if (ref[0] !== '#') return NAMED.get(ref) ?? entity;
  const code = /^#[xX]/.test(ref) ? parseInt(ref.slice(2), 16) : parseInt(ref.slice(1), 10);
  return code === 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff) ? '�' : String.fromCodePoint(code);
}

const isWordChar = (c) => c !== undefined && /[\p{L}\p{N}]/u.test(c);

/** Reads one line's inline content. `plain` is false if anything could change how it is displayed. */
function inline(source) {
  let text = '';
  let plain = true;
  for (let i = 0; i < source.length; i++) {
    const c = source[i];
    const rest = source.slice(i);
    if (c === '\\' && i + 1 < source.length && ESCAPABLE.test(source[i + 1])) {
      text += source[++i];
    } else if (c === '_' && isWordChar(source[i - 1]) && isWordChar(source[i + 1])) {
      text += c; // inside a word an underscore is just an underscore
    } else if (c === '*' || c === '_' || c === '`' || c === '^' || (c === '~' && (source[i + 1] === '~' || source[i - 1] === '~'))) {
      plain = false; // emphasis, code, superscript, strikethrough: the mark itself is not displayed
    } else if (c === '&' && ENTITY.test(rest)) {
      const [entity] = ENTITY.exec(rest);
      plain = false;
      text += decodeEntity(entity);
      i += entity.length - 1;
    } else if (c === '[') {
      const link = /^\[((?:[^\]\\]|\\.)*)\]\(((?:[^)\\]|\\.)*)\)/.exec(rest);
      if (link) {
        plain = false; // only the link text is displayed
        text += inline(link[1]).text;
        i += link[0].length - 1;
      } else {
        if (/^\[(?:[^\]\\]|\\.)*\](?:\[|:)/.test(rest)) plain = false; // reference-style link or definition
        text += c;
      }
    } else {
      // Images, spoilers, autolinks and raw HTML are displayed differently from how they are typed.
      if ((c === '!' && source[i + 1] === '[') || (c === '>' && source[i + 1] === '!') || (c === '!' && source[i + 1] === '<') || (c === '<' && /[a-zA-Z/!]/.test(source[i + 1] ?? ''))) plain = false;
      text += c;
    }
  }
  return { text, plain };
}

// Block-level syntax this module does not model: headings, lists, code, rules, tables, setext underlines.
const UNMODELLED_BLOCK = /^ {0,3}(?:#{1,6}(?:\s|$)|[-*+](?:\s|$)|\d{1,9}[.)](?:\s|$)|```|~~~|(?:[-*_]\s*){3,}$|=+\s*$)|^(?:\t| {4,})\S|^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)+\|?\s*$/;

/**
 * @param {string} markdown
 * @returns {{ text: string, exact: boolean }} The displayed text, and whether this reading is certain.
 */
export function markdownToText(markdown) {
  let exact = true;
  const paragraphs = [];
  let lines = []; // displayed lines of the paragraph being read
  let current = null; // the displayed line being assembled, or null between paragraphs
  const endParagraph = () => {
    if (current !== null) lines.push(current);
    if (lines.length) paragraphs.push(lines.join('\n'));
    lines = [];
    current = null;
  };

  for (const raw of String(markdown).replace(/\r\n?/g, '\n').split('\n')) {
    let line = raw;
    const quote = /^ {0,3}(?:>(?!!) ?)+/.exec(line);
    if (quote) line = line.slice(quote[0].length); // a quotation shows its text without the ">"
    if (!line.trim()) {
      endParagraph();
      continue;
    }
    if (UNMODELLED_BLOCK.test(line)) exact = false;
    // Two trailing spaces or a trailing backslash end the displayed line; any other
    // line break inside a paragraph is displayed as a space.
    const trailingBackslashes = /\\*$/.exec(line)[0].length;
    const hardBreak = / {2,}$/.test(line) || trailingBackslashes % 2 === 1;
    let content = line.replace(/[ \t]+$/, '');
    if (trailingBackslashes % 2 === 1) content = content.slice(0, -1);
    const { text, plain } = inline(content.replace(/^[ \t]+/, ''));
    if (!plain) exact = false;
    current = current === null ? text : `${current} ${text}`;
    if (hardBreak) {
      lines.push(current);
      current = null;
    }
  }
  endParagraph();
  return { text: paragraphs.join('\n\n'), exact };
}
