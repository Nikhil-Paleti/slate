// A small Markdown renderer for task descriptions. It escapes everything
// first and only ever adds its own tags, so whatever a task says (or an
// agent wrote into it) can't run script or load anything. Links must be
// http, https or mailto, and open in a new tab without a referrer.
//
// Covers: # to ###### headings, paragraphs, - and 1. lists and
// lists in them, - [ ] task lists, > quotes,
// ``` code blocks, `code`, **bold**, *italic*, ~~strike~~, [links](https://…),
// bare https:// links, --- rules, | tables | and ![pictures](slate-file:<id>)
// kept in slate. A picture has no address here, only its id, for what draws
// it to look up; one on another site is shown as a link.

const ESC: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ESC[c]!);
}

function safeUrl(url: string): string | null {
  const u = url.trim();
  return /^(https?:\/\/|mailto:)[^\s<>"'\u0000\u0001]+$/i.test(u) ? u : null;
}

function link(url: string, text: string): string {
  return `<a href="${url}" target="_blank" rel="noopener noreferrer">${text}</a>`;
}

/** The text that shows a file kept in slate. */
export function pictureText(id: string, alt: string): string {
  return `![${alt.replace(/[[\]\n]/g, ' ').trim()}](slate-file:${id})`;
}

/** The ids of the files a text shows, each once. */
export function filesIn(text: string): string[] {
  return [...new Set([...text.matchAll(/\(slate-file:([\w-]{1,64})\)/g)].map((m) => m[1]!))];
}

/** Inline marks on one line of raw text. */
export function inline(raw: string): string {
  // Pull code spans out first so nothing inside them is touched.
  const codes: string[] = [];
  const raws: string[] = [];
  let s = raw.replace(/`([^`\n]+)`/g, (_, c: string) => {
    codes.push(`<code>${escapeHtml(c)}</code>`);
    raws.push(c);
    return `\u0000${codes.length - 1}\u0000`;
  });
  const links: string[] = [];
  s = s.replace(/!\[([^\]\n]*)\]\(([^)\s]+)\)/g, (whole, words: string, url: string) => {
    // The words are read out, not drawn, so code in them is only its text.
    const alt = words.replace(/\u0000(\d+)\u0000/g, (_, i: string) => raws[Number(i)]!);
    const file = /^slate-file:([\w-]{1,64})$/.exec(url);
    const ok = safeUrl(url);
    if (file) links.push(`<img data-file="${file[1]!}" alt="${escapeHtml(alt)}">`);
    else if (ok) links.push(link(escapeHtml(ok), escapeHtml(alt || ok)));
    else return whole;
    return `\u0001${links.length - 1}\u0001`;
  });
  s = s.replace(/\[([^\]\n]+)\]\(([^)\s]+)\)/g, (whole, text: string, url: string) => {
    const ok = safeUrl(url);
    if (!ok) return whole;
    links.push(link(escapeHtml(ok), inlineMarks(escapeHtml(text))));
    return `\u0001${links.length - 1}\u0001`;
  });
  s = s.replace(/(^|[\s(])(https?:\/\/[^\s<>"'()\u0000\u0001]+[^\s<>"'().,;:!?\u0000\u0001])/g, (_, pre: string, url: string) => {
    links.push(link(escapeHtml(url), escapeHtml(url)));
    return `${pre}\u0001${links.length - 1}\u0001`;
  });
  s = escapeHtml(s);
  s = inlineMarks(s);
  // Twice: a picture can be what a link is on.
  for (let k = 0; k < 2; k++) s = s.replace(/\u0001(\d+)\u0001/g, (_, i: string) => links[Number(i)]!);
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

/** Lines that start something other than a paragraph. */
const BLOCK = /^\s*(```|#{1,6}\s|>|[-*+]\s|\d+[.)]\s)/;

/** A table row's cells; \| is a bar in the text, not an edge. */
function cells(row: string): string[] {
  const bare = row.replace(/\\\|/g, '\u0002').trim().replace(/^\|/, '').replace(/\|$/, '');
  return bare.split('|').map((c) => c.replace(/\u0002/g, '|').trim());
}

/** The line under a table's head (| --- | :-: |) as each column's align attribute, or null where no table starts. */
function columns(head: string, under: string | undefined): string[] | null {
  if (!head.includes('|') || !under?.includes('|')) return null;
  const marks = cells(under);
  if (marks.length !== cells(head).length || !marks.every((m) => /^:?-+:?$/.test(m))) return null;
  return marks.map((m) => (m.endsWith(':') ? ` align="${m.startsWith(':') ? 'center' : 'right'}"` : ''));
}

/** Whether a line goes on with the paragraph above it. */
function isText(lines: string[], i: number): boolean {
  const line = lines[i]!;
  return !!line.trim() && !RULE.test(line) && !BLOCK.test(line) && !columns(line, lines[i + 1]);
}

/** A list item's line: how far in it is, its mark, and its text. */
const ITEM = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;

/** How far in a line starts, a tab reaching the next fourth column. */
function indent(line: string): number {
  let n = 0;
  for (const c of line) {
    if (c === '\t') n += 4 - (n % 4);
    else if (c === ' ') n++;
    else break;
  }
  return n;
}

/** The line moved `by` columns toward the edge, or as far as it goes. */
function outdent(line: string, by: number): string {
  const n = indent(line);
  return ' '.repeat(Math.max(0, n - by)) + line.replace(/^[ \t]*/, '');
}

/** Markdown as safe HTML. With `ticks`, a task list's boxes can be ticked: each carries its line in the text, for setTick. */
export function renderMarkdown(src: string, ticks = false): string {
  // The control characters are what inline() and cells() hold places with.
  return blocks(src.replace(/[\u0000-\u0002]/g, '').replace(/\r\n?/g, '\n').split('\n'), ticks ? 0 : null);
}

/** The text with the task on this line ticked or cleared, and nothing else changed. */
export function setTick(src: string, line: number, done: boolean): string {
  const parts = src.split(/(\r\n?|\n)/); // every other part is a line break
  const at = line * 2;
  if (at < parts.length) parts[at] = parts[at]!.replace(/^([\s>]*(?:[-*+]|\d+[.)])\s+\[)[ xX](?=\])/, `$1${done ? 'x' : ' '}`);
  return parts.join('');
}

/** `at` is where in the text these lines start, or null where nothing can be ticked. */
function blocks(lines: string[], at: number | null, depth = 0): string {
  // Lists and quotes this deep are no longer drawn, only their text.
  if (depth > 20) return lines.map(inline).join('<br>');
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
    const cols = columns(line, lines[i + 1]);
    if (cols) {
      const row = (tag: string, text: string) => {
        const cs = cells(text);
        return `<tr>${cols.map((align, c) => `<${tag}${align}>${inline(cs[c] ?? '')}</${tag}>`).join('')}</tr>`;
      };
      const rows: string[] = [];
      i += 2;
      while (i < lines.length && lines[i]!.trim() && !RULE.test(lines[i]!) && !BLOCK.test(lines[i]!)) rows.push(row('td', lines[i++]!));
      out.push(`<table><thead>${row('th', line)}</thead>${rows.length ? `<tbody>${rows.join('')}</tbody>` : ''}</table>`);
      continue;
    }
    if (/^\s*>/.test(line)) {
      const from = at === null ? null : at + i;
      const body: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i]!)) body.push(lines[i++]!.replace(/^\s*>\s?/, ''));
      out.push(`<blockquote>${blocks(body, from, depth + 1)}</blockquote>`);
      continue;
    }
    const first = ITEM.exec(line);
    if (first) {
      const kind = (mark: string) => (/\d/.test(mark) ? 'ol' : 'ul');
      const tag = kind(first[2]!);
      const start = tag === 'ol' ? parseInt(first[2]!, 10) : 1;
      const edge = indent(line);
      const items: string[] = [];
      for (let m: RegExpExecArray | null = first; m; ) {
        const box = at === null ? ' disabled' : ` data-line="${at + i}"`;
        i++;
        const task = /^\[( |x|X)\]\s+(.*)$/.exec(m[3]!);
        const text = inline(task ? task[2]! : m[3]!);
        // A box that can be ticked is named by its words.
        const name = at === null ? '' : ` aria-label="${text.replace(/<[^>]*>/g, '')}"`;
        let item = task ? `<li class="task"><input type="checkbox"${box}${name}${task[1] === ' ' ? '' : ' checked'}> ${text}` : `<li>${text}`;
        // Two columns in from the item's mark is inside the item: more of its text, then anything else.
        const within = () => i < lines.length && indent(lines[i]!) >= edge + 2;
        while (within() && isText(lines, i)) item += `<br>${inline(lines[i++]!.trim())}`;
        const from = at === null ? null : at + i;
        const inside: string[] = [];
        while (within() || (i < lines.length && !lines[i]!.trim())) inside.push(lines[i++]!);
        const by = indent(inside.find((l) => l.trim()) ?? '');
        items.push(`${item}${blocks(inside.map((l) => outdent(l, by)), from, depth + 1)}</li>`);
        m = i < lines.length && !RULE.test(lines[i]!) ? ITEM.exec(lines[i]!) : null;
        if (m && kind(m[2]!) !== tag) m = null;
      }
      out.push(`<${tag}${start === 1 ? '' : ` start="${start}"`}>${items.join('')}</${tag}>`);
      continue;
    }
    // Always takes the line it's on, so nothing can hold the loop still.
    const para: string[] = [inline(lines[i++]!)];
    while (i < lines.length && isText(lines, i)) para.push(inline(lines[i++]!));
    out.push(`<p>${para.join('<br>')}</p>`);
  }
  return out.join('');
}
