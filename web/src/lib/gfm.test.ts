// Goes through every example in the standard that GitHub's Markdown is made
// of, so a gap shows by itself. SKIP names the ones slate reads its own way.

import { tests } from 'commonmark-spec';
import { describe, expect, it } from 'vitest';
import { renderMarkdown } from './markdown';

/** Addresses in the examples are mostly on no site, which slate has none of. */
const sited = (s: string) => s.replace(/(?<=[(<:"\s])\/(?=(?:url|uri|my|bar|path|train|f&|f%|foo))/g, 'https://a.b/');

/** The example's HTML the way slate would write it: lines stay lines, and an item's own text is one with it. */
function expected(html: string): string {
  const blocks = html
    .replace(/<br \/>\n?/g, '\n')
    .replace(/<(hr|img[^>]*?) \/>/g, '<$1>')
    .replace(/<code class="[^"]*">/g, '<code>')
    .split(/(<pre>[\s\S]*?<\/pre>)/)
    .map((part) =>
      part.startsWith('<pre>')
        ? part.replace(/\n<\/code>/, '</code>')
        : part
            .replace(/(<\/?(?:p|ul|ol|li|blockquote|h\d|hr|table|thead|tbody|tr)\b[^>]*>)\n*/g, '$1')
            .replace(/\n*(<\/?(?:p|ul|ol|li|blockquote|hr)\b[^>]*>)/g, '$1')
            .replace(/\n/g, '<br>'),
    )
    .join('');
  return items(blocks.replace(/(<\/pre>)(?:<br>)+/g, '$1').replace(/(?:<br>)+(<pre>)/g, '$1'));
}

const items = (html: string) => html.replace(/<li>(?:<br>)*<p>(.*?)<\/p>/g, '<li>$1').replace(/&quot;/g, '"').replace(/&#39;/g, "'");
const actual = (md: string) => items(renderMarkdown(md).replace(/ target="_blank" rel="noopener noreferrer"/g, ''));

const SKIP: Record<string, number[]> = {
  // Kinder than the standard: a list set in by two spaces under "1. a" is in it.
  'nested under a number': [267],
  // A line under a heading in an item is a paragraph of its own.
  'after a heading in an item': [270],
  // A tag is only text.
  'has HTML in it': [278, 279],
  // Each line of a paragraph is still read on its own.
  'goes on over a line end': [51, 52, 65, 91, 196, 287],
};

/** What readInline has yet to learn. */
const LATER = /^(Backslash|Entity|Code spans|Emphasis|Links|Images|Autolinks|Raw HTML|Hard line|Soft line|Textual|Inlines|HTML blocks|Link reference)/;
const skipped = new Set(Object.values(SKIP).flat());

describe('the standard', () => {
  for (const t of tests) {
    if (process.env.ONLY && !new RegExp(process.env.ONLY).test(t.section)) continue;
    if (skipped.has(t.number) || LATER.test(t.section)) continue;
    it(`${t.section} ${t.number}`, () => {
      const md = sited(t.markdown).replace(/→/g, '\t').replace(/\n$/, '');
      expect(actual(md)).toBe(expected(sited(t.html).replace(/→/g, '\t')).replace(/<br>$/, ''));
    });
  }
});
