// Goes through every example in the standard that GitHub's Markdown is made
// of, so a gap shows by itself. SKIP names the ones slate reads its own way.

import { tests } from 'commonmark-spec';
import { describe, expect, it } from 'vitest';
import { renderMarkdown } from './markdown';

/** Most addresses in the examples are a page with no site, which slate has none of: they're put on one. */
const sited = (md: string) => md.replace(/(\]\([ \t]*<?|^[ >]*\[(?:\\.|[^\]\\])*\]:[ \t]*\n?[ \t]*<?)(?![a-z][\w+.-]+:|[)>\s"'<[])\/?/gm, '$1https://a.b/');
const page = (to: string) => (/^[a-z][\w+.-]+:/i.test(to) ? to : `https://a.b/${to.replace(/^\//, '')}`);

/** An example's HTML the way slate writes it: a line end shows, an item's own text is one with it, and a picture on a site is a link. */
function expected(html: string): string {
  return html
    .replace(/<a href="([^"]*)"/g, (_, to: string) => `<a href="${page(to)}"`)
    .replace(/<img src="([^"]*)" alt="([^"]*)"( title="[^"]*")? \/>/g, (_, to: string, alt: string, title = '') => `<a href="${page(to)}"${title}>${alt || page(to)}</a>`)
    .replace(/<br \/>\n?/g, '\n')
    .replace(/<hr \/>/g, '<hr>')
    .replace(/<code class="[^"]*">/g, '<code>')
    .split(/(<pre>[\s\S]*?<\/pre>)/)
    .map((part) =>
      part.startsWith('<pre>')
        ? part.replace(/\n<\/code>/, '</code>')
        : part
            .replace(/(<\/?(?:p|ul|ol|li|blockquote|h\d|hr)\b[^>]*>)\n*/g, '$1')
            .replace(/\n*(<\/?(?:p|ul|ol|li|blockquote|hr)\b[^>]*>)/g, '$1')
            .replace(/<h\d>[\s\S]*?<\/h\d>/g, (h) => h.replace(/\n/g, ' '))
            .replace(/\n/g, '<br>'),
    )
    .join('')
    .replace(/(<\/pre>)(?:<br>)+/g, '$1')
    .replace(/(?:<br>)+(<pre>)/g, '$1');
}

/** What doesn't matter: how an address or a quote mark is written, and the paragraph an item's text is in. */
const alike = (html: string) =>
  html
    .replace(/<li>(?:<br>)*<p>(.*?)<\/p>/g, '<li>$1')
    .replace(/ target="_blank" rel="noopener noreferrer"/g, '')
    .replace(/&#39;/g, "'")
    .replace(/href="([^"]*)"/g, (_, to: string) => `href="${decodeURIComponent(to.replace(/%(?![\da-f]{2})/gi, '%25').replace(/&quot;/g, '"')).replace(/%(?=[\da-f]{2})/gi, '%25')}"`)
    .replace(/&quot;/g, '"')
    .replace(/<br>$/, '')
    .replace(/title="[^"]*"/g, (t) => t.replace(/<br>/g, '\n'))
    // An address that isn't in a link is one in slate, by itself.
    .replace(/<a href="(https:\/\/a\.b\/[^"]*)">\1<\/a>/g, '$1')
    .replace(/(?<!")https:\/\/a\.b\//g, '/')
    .replace(/(?<=[(:\s]|&lt;)\/(?=\w)/g, '');

const SKIP: Record<string, number[]> = {
  // A tag is only text here, and what's in it isn't read.
  'has HTML in it': [...Array.from({ length: 43 }, (_, i) => 118 + i), 278, 279, 170, 307, 317, 344, 474, 475, 476, 488, 490, 491, 520, 532, ...[609, 610, 611, 612, 613, 619, 621, 624, 625, 626, 627, 628], 639, 640],
  // A link with no address, or one the app wouldn't open, stays as it's written.
  'goes nowhere': [169, 483, 484, 500, 503, 563, 592, 594, 595, 597],
  // GitHub adds these to the standard, as slate does.
  'links an address on its own': [604, 607, 608],
  // slate knows the common names, not all 2,125.
  'has a rare name for a letter': [311],
  'has a line end written as a number': [325],
  // Kinder than the standard: a list set in by two spaces under "1. a" is in it, and bold can sit right against a word.
  'reads what was meant': [267, 379, 391],
  // A line under a heading in an item is a paragraph of its own.
  'after a heading in an item': [270],
};
const skipped = new Set(Object.values(SKIP).flat());

describe('the standard', () => {
  for (const t of tests) {
    if (process.env.ONLY && !new RegExp(process.env.ONLY).test(t.section)) continue;
    if (skipped.has(t.number)) continue;
    it(`${t.section} ${t.number}`, () => {
      const [md, html] = [t.markdown, t.html].map((x) => x.replace(/→/g, '\t'));
      expect(alike(renderMarkdown(sited(md!)))).toBe(alike(expected(html!)));
    });
  }
});
