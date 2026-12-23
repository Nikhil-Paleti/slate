// A small Markdown renderer for task descriptions. It escapes everything
// first and only ever adds its own tags, so whatever a task says (or an
// agent wrote into it) can't run script or load anything. Links must be
// http, https or mailto, and open in a new tab without a referrer.
//
// Covers: # to ###### headings, paragraphs, - and 1. lists, - [ ] task lists, > quotes,
// ``` code blocks, `code`, **bold**, *italic*, ~~strike~~, [links](https://…),
// bare https:// links, and --- rules.

const ESC: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ESC[c]!);
}

function safeUrl(url: string): string | null {
  const u = url.trim();
  return /^(https?:\/\/|mailto:)[^\s<>"'\u0000]+$/i.test(u) ? u : null;
}

function link(url: string, text: string): string {
  return `<a href="${url}" target="_blank" rel="noopener noreferrer">${text}</a>`;
}

/** Inline marks on one line of raw text. */
export function inline(raw: string): string {
  // Pull code spans out first so nothing inside them is touched.
  const codes: string[] = [];
  let s = raw.replace(/`([^`\n]+)`/g, (_, c: string) => {
    codes.push(`<code>${escapeHtml(c)}</code>`);
    return `\u0000${codes.length - 1}\u0000`;
  });
  const links: string[] = [];
  s = s.replace(/\[([^\]\n]+)\]\(([^)\s]+)\)/g, (whole, text: string, url: string) => {
    const ok = safeUrl(url);
    if (!ok) return whole;
    links.push(link(escapeHtml(ok), inlineMarks(escapeHtml(text))));
    return `\u0001${links.length - 1}\u0001`;
  });
  s = s.replace(/(^|[\s(])(https?:\/\/[^\s<>"'()\u0000]+[^\s<>"'().,;:!?\u0000])/g, (_, pre: string, url: string) => {
    links.push(link(escapeHtml(url), escapeHtml(url)));
    return `${pre}\u0001${links.length - 1}\u0001`;
  });
  s = escapeHtml(s);
  s = inlineMarks(s);
  s = s.replace(/\u0001(\d+)\u0001/g, (_, i: string) => links[Number(i)]!);
  return s.replace(/\u0000(\d+)\u0000/g, (_, i: string) => codes[Number(i)]!);
}

function inlineMarks(s: string): string {
  return s
    .replace(/\*\*([^*\n]+)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^*\w])\*([^*\n]+)\*(?![*\w])/g, '$1<em>$2</em>')
    .replace(/(^|[^_\w])_([^_\n]+)_(?![_\w])/g, '$1<em>$2</em>')
    .replace(/~~([^~\n]+)~~/g, '<del>$1</del>');
}

/** Three or more of one mark alone on a line: ---, *** or - - -. */
const RULE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;

export function renderMarkdown(src: string): string {
  // The control characters are what inline() holds places with.
  const lines = src.replace(/[\u0000-\u0002]/g, '').replace(/\r\n?/g, '\n').split('\n');
  const out: string[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i]!;
    const fence = /^\s*```/.exec(line);
    if (fence) {
      const body: string[] = [];
      i++;
      while (i < lines.length && !/^\s*```/.test(lines[i]!)) body.push(lines[i++]!);
      i++;
      out.push(`<pre><code>${escapeHtml(body.join('\n'))}</code></pre>`);
      continue;
    }
    if (!line.trim()) {
      i++;
      continue;
    }
    const h = /^ {0,3}(#{1,6})\s+(.*)$/.exec(line);
    if (h) {
      const level = h[1]!.length; // mica's prose gives h1, h2 and h3 a size each, and h4 to h6 h3's.
      out.push(`<h${level}>${inline(h[2]!)}</h${level}>`);
      i++;
      continue;
    }
    // Before lists, since "- - -" starts like one.
    if (RULE.test(line)) {
      out.push('<hr>');
      i++;
      continue;
    }
    if (/^\s*>/.test(line)) {
      const body: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i]!)) body.push(lines[i++]!.replace(/^\s*>\s?/, ''));
      out.push(`<blockquote>${renderMarkdown(body.join('\n'))}</blockquote>`);
      continue;
    }
    const bullet = /^\s*[-*+]\s+/;
    const numbered = /^\s*\d+[.)]\s+/;
    if (bullet.test(line) || numbered.test(line)) {
      const ordered = numbered.test(line);
      const re = ordered ? numbered : bullet;
      const items: string[] = [];
      while (i < lines.length && re.test(lines[i]!) && !RULE.test(lines[i]!)) {
        const text = lines[i++]!.replace(re, '');
        const task = /^\[( |x|X)\]\s+(.*)$/.exec(text);
        items.push(
          task
            ? `<li class="task"><input type="checkbox" disabled${task[1] === ' ' ? '' : ' checked'}> ${inline(task[2]!)}</li>`
            : `<li>${inline(text)}</li>`,
        );
      }
      const tag = ordered ? 'ol' : 'ul';
      out.push(`<${tag}>${items.join('')}</${tag}>`);
      continue;
    }
    // Always takes the line it's on, so nothing can hold the loop still.
    const para: string[] = [inline(lines[i++]!)];
    while (
      i < lines.length &&
      lines[i]!.trim() &&
      !RULE.test(lines[i]!) &&
      !/^\s*(```|#{1,6}\s|>|[-*+]\s|\d+[.)]\s)/.test(lines[i]!)
    ) {
      para.push(inline(lines[i++]!));
    }
    out.push(`<p>${para.join('<br>')}</p>`);
  }
  return out.join('');
}
