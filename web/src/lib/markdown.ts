// Markdown for descriptions and notes, read into a tree that the page
// editor and this file's HTML both use, so a text looks the same wherever
// it shows. The HTML escapes everything and only ever adds its own tags, so
// whatever a task says (or an agent wrote into it) can't run script or load
// anything. Links must be http, https or mailto, and open in a new tab
// without a referrer. One to github.com/… goes to https://github.com/….
//
// Covers: # to ###### headings, paragraphs, - and 1. lists and
// lists in them, - [ ] task lists, > quotes,
// ``` code blocks, `code`, **bold**, *italic*, ~~strike~~, [links](https://…),
// bare https:// and github.com/… links, --- rules, | tables | and ![pictures](slate-file:<id>)
// kept in slate, and \ before a mark that's only itself. A picture has no
// address here, only its id, for what draws it to look up; one on another
// site is shown as a link.

export type Inline =
  | { kind: 'text'; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'strong' | 'em' | 'strike'; inside: Inline[] }
  /** `bare`: an address on its own in the text. */
  | { kind: 'link'; href: string; inside: Inline[]; bare?: boolean }
  | { kind: 'picture'; file: string; alt: string };

export interface ListItem {
  /** Whether its box is ticked, or null where it has none. */
  done: boolean | null;
  lines: Inline[][];
  inside: Block[];
}

export type Align = 'left' | 'center' | 'right' | null;

export type Block =
  | { kind: 'heading'; level: number; text: Inline[] }
  /** `deep`: nested too far to be drawn as what it is. */
  | { kind: 'paragraph'; lines: Inline[][]; deep?: boolean }
  | { kind: 'list'; ordered: boolean; start: number; mark: string; items: ListItem[] }
  | { kind: 'quote'; inside: Block[] }
  | { kind: 'code'; info: string; text: string }
  | { kind: 'rule' }
  | { kind: 'table'; align: Align[]; rows: Inline[][][] };

const ESC: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ESC[c]!);
}

/** The address if a text may link to it. */
export function safeUrl(url: string): string | null {
  const u = url.trim();
  return /^(https?:\/\/|mailto:)[^\s<>"']+$/i.test(u) ? u : null;
}

/** What a site's name ends in where it stands on its own, as in "see notes.com". */
const SITES = 'com|org|net|edu|gov|io|dev|ai|app|co|uk|eu';
/** These end a file or a word as often, so they need a page after them: docs.rs/serde is a link and main.rs isn't. */
const SITES_WITH_PAGE = `${SITES}|rs|sh|me|gg|fm|tv|us|ca|de|fr|it|es|nl|ch|se|no|pl|be|at|in|jp|au|nz|xyz|so|to|cc|ly|gl|gle|info|blog|page|pub|wiki|news|tech|cloud|site|online|store|shop|design|tools|studio|team|work|space|world|live|video|chat|social|systems|network|computer|science|academy|school|edu|mil|int`;
const HOST = '(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\\.)+';
/** An address without its https://, where it can only be one. */
const SITE = new RegExp(`(?:www\\.${HOST}[a-z]{2,}|${HOST}(?:${SITES})|${HOST}(?:${SITES_WITH_PAGE})(?=[:\\d]*/[^\\s/]))(?![\\w@-]|\\.\\w)(?::\\d+)?(?:[/?#][^\\s<>"'()\`]*)?`, 'iy');
/** The same where [words](…) already say it's a link: any name with a dot that isn't a file's. */
const NAMED_SITE = new RegExp(`^${HOST}(?!(?:md|rs|py|js|ts|jsx|tsx|json|txt|html?|css|sh|toml|ya?ml|csv|pdf|png|jpe?g|gif|svg|webp|zip|mov|mp4|cc|cpp|java|sql|log|lock|svelte)$)[a-z]{2,}(?::\\d+)?(?:[/?#][^\\s<>"']*)?$`, 'i');

/** Where [words](to) lead, or null where they can't. */
export function linkTo(to: string): string | null {
  return safeUrl(to) ?? (NAMED_SITE.test(to) ? `https://${to}` : null);
}

/** Where a text leads if all of it is an address. */
export function bareLink(text: string): string | null {
  const [first, more] = readInline(text);
  return first?.kind === 'link' && first.bare && !more ? first.href : null;
}

/** The text that shows a file kept in slate. */
export function pictureText(id: string, alt: string): string {
  return `![${alt.replace(/[[\]\n]/g, ' ').trim()}](slate-file:${id})`;
}

/** The ids of the files a text shows, each once. */
export function filesIn(text: string): string[] {
  return [...new Set([...text.matchAll(/\(slate-file:([\w-]{1,64})\)/g)].map((m) => m[1]!))];
}

const PUNCTUATION = /[!-/:-@[-`{-~]/;
const PICTURE = /!\[((?:\\.|[^\\\]\n])*)\]\(([^)\s]+)\)/y;
/** Its words can hold a picture and code; its address, brackets in pairs. */
const LINK = /\[((?:\\.|`[^`\n]+`|!\[(?:\\.|[^\\\]\n])*\]\([^)\s]+\)|[^\\\]\n])+)\]\(((?:[^()\s]|\([^()\s]*\))+)\)/y;
const TICKS = /`+/y;
const ADDRESS = /https?:\/\/[^\s<>"'()`]+/y;

function at(re: RegExp, s: string, i: number): RegExpExecArray | null {
  re.lastIndex = i;
  return re.exec(s);
}

/** The last place a link or picture could still end: past it, a [ is only a [. */
const lastLink = (s: string): number => Math.min(s.lastIndexOf(']('), s.lastIndexOf(')'));

/** Marks found but not matched yet: `**`, `*`, `_` or `~~`, as many as are left. */
interface Marks {
  kind: 'marks';
  char: string;
  left: number;
  opens: boolean;
  closes: boolean;
}

/** One line of raw text as what it says. */
export function readInline(s: string, links = true): Inline[] {
  const out: (Inline | Marks)[] = [];
  let text = '';
  /** Runs of backticks with no other as long after them, so they're looked for once. */
  const lone = new Set<number>();
  const last = lastLink(s);
  /** Right after a mark with a \, where no address starts. */
  let past = -1;
  const push = (x: Inline | Marks) => {
    if (text) out.push({ kind: 'text', text });
    text = '';
    out.push(x);
  };
  let i = 0;
  while (i < s.length) {
    const c = s[i]!;
    if (c === '\\' && PUNCTUATION.test(s[i + 1] ?? '')) {
      text += s[i + 1];
      i += 2;
      if (s[i - 1] !== '(') past = i;
      continue;
    }
    if (c === '`') {
      const run = at(TICKS, s, i)![0];
      const end = lone.has(run.length) ? -1 : closing(s, i + run.length, run.length);
      if (end < 0) lone.add(run.length);
      if (end > i + run.length) {
        const code = s.slice(i + run.length, end);
        // Spaces inside both ends are only there to keep a ` off the marks.
        push({ kind: 'code', text: /^ .*[^ ].* $|^ [^ ] $/.test(code) && run.length > 1 ? code.slice(1, -1) : code });
        i = end + run.length;
      } else {
        text += run;
        i += run.length;
      }
      continue;
    }
    if (c === '!' && i < last) {
      const found = picture(s, i);
      if (found) {
        push(found.what);
        i = found.end;
        continue;
      }
    }
    if (links && c === '[' && i < last) {
      const m = at(LINK, s, i);
      const href = m && linkTo(m[2]!);
      if (m && href) {
        push({ kind: 'link', href, inside: readInline(m[1]!, false) });
        i += m[0].length;
        continue;
      }
    }
    if (links && i !== past && /[a-z0-9]/i.test(c) && (i === 0 || /[\s(*_~]/.test(s[i - 1]!))) {
      const url = address(s, i);
      if (url) {
        push({ kind: 'link', href: safeUrl(url) ?? `https://${url}`, inside: [{ kind: 'text', text: url }], bare: true });
        i += url.length;
        continue;
      }
    }
    if (c === '*' || c === '_' || c === '~') {
      let n = 1;
      while (s[i + n] === c) n++;
      const marks = marksAt(s, i, c, n);
      if (marks) push(marks);
      else text += s.slice(i, i + n);
      i += n;
      continue;
    }
    text += c;
    i++;
  }
  if (text) out.push({ kind: 'text', text });
  return pair(out);
}

/** Where the next run of exactly `n` backticks starts, or -1. */
function closing(s: string, from: number, n: number): number {
  const runs = /`+/g;
  runs.lastIndex = from;
  for (let m = runs.exec(s); m; m = runs.exec(s)) if (m[0].length === n) return m.index;
  return -1;
}

function picture(s: string, i: number): { what: Inline; end: number } | null {
  const m = at(PICTURE, s, i);
  if (!m) return null;
  const alt = m[1]!.replace(/\\([!-/:-@[-`{-~])|`([^`\n]+)`/g, (_, mark?: string, code?: string) => mark ?? code!);
  const file = /^slate-file:([\w-]{1,64})$/.exec(m[2]!);
  const end = i + m[0].length;
  if (file) return { what: { kind: 'picture', file: file[1]!, alt }, end };
  const href = safeUrl(m[2]!);
  return href ? { what: { kind: 'link', href, inside: [{ kind: 'text', text: alt || href }] }, end } : null;
}

/** The address written at `i`, without the full stop or bracket that ends the sentence, or a link glued to it. */
function address(s: string, i: number): string | null {
  const m = at(ADDRESS, s, i) ?? at(SITE, s, i);
  if (!m) return null;
  let url = m[0];
  const last = lastLink(s) - i;
  for (let k = url.indexOf('['); k >= 0 && k < last; k = url.indexOf('[', k + 1)) {
    if (!at(LINK, s, i + k)) continue;
    url = url.slice(0, url[k - 1] === '!' ? k - 1 : k);
    break;
  }
  url = url.replace(/[.,;:!?*_~]+$/, '');
  return /^https?:\/\/$/.test(url) ? null : url;
}

const isSpace = (c: string | undefined): boolean => c === undefined || /\s/.test(c);
const isMark = (c: string | undefined): boolean => c !== undefined && /[\p{P}\p{S}]/u.test(c);

/** Whether marks can open or close what they're around, by what's beside them; null when neither. */
function marksAt(s: string, i: number, char: string, n: number): Marks | null {
  if (char === '~' && n !== 2) return null;
  const before = s[i - 1];
  const after = s[i + n];
  // Two or more can sit right against a word: "**Note:**this". One is more often just a star.
  const loose = char !== '_' && n > 1;
  let opens = !isSpace(after) && (loose || !isMark(after) || isSpace(before) || isMark(before));
  let closes = !isSpace(before) && (loose || !isMark(before) || isSpace(after) || isMark(after));
  // snake_case stays as it is.
  if (char === '_') [opens, closes] = [opens && (!closes || isMark(before)), closes && (!opens || isMark(after))];
  return opens || closes ? { kind: 'marks', char, left: n, opens, closes } : null;
}

/** Matches opening marks to closing ones, nearest first, the way CommonMark does. */
function pair(list: (Inline | Marks)[]): Inline[] {
  const out: (Inline | Marks)[] = [];
  const both = (m: Marks) => m.opens && m.closes;
  /** Where to stop looking for what opens a mark, once nothing before it did. */
  const seen: Record<string, number> = {};
  for (const x of list) {
    if (x.kind !== 'marks' || !x.closes) {
      out.push(x);
      continue;
    }
    for (;;) {
      const key = `${x.char}${both(x)}${x.left % 3}`;
      const stop = seen[key] ?? 0;
      let k = out.length - 1;
      for (; k >= stop; k--) {
        const o = out[k]!;
        if (o.kind !== 'marks' || o.char !== x.char || !o.opens || !o.left) continue;
        if ((both(o) || both(x)) && (o.left + x.left) % 3 === 0 && (o.left % 3 || x.left % 3)) continue;
        break;
      }
      if (k < stop) seen[key] = out.length;
      if (k < stop || !x.left) break;
      const o = out[k] as Marks;
      const n = Math.min(o.left, x.left, 2);
      const inside = plain(out.splice(k + 1));
      o.left -= n;
      x.left -= n;
      if (!o.left) out.pop();
      out.push({ kind: x.char === '~' ? 'strike' : n === 2 ? 'strong' : 'em', inside });
    }
    if (x.left) out.push(x);
  }
  return plain(out);
}

/** What's left of marks that matched nothing is text. */
function plain(list: (Inline | Marks)[]): Inline[] {
  const out: Inline[] = [];
  for (const x of list) {
    const now: Inline = x.kind === 'marks' ? { kind: 'text', text: x.char.repeat(x.left) } : x;
    const last = out.at(-1);
    if (now.kind === 'text' && last?.kind === 'text') out[out.length - 1] = { kind: 'text', text: last.text + now.text };
    else out.push(now);
  }
  return out;
}

/** Three or more of one mark alone on a line: ---, *** or - - -. */
export const RULE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;

/** The line code starts on: three backticks or more, and what language it is. */
const FENCE = /^\s*(`{3,})([^`]*)$/;

/** Lines that start something other than a paragraph. */
const BLOCK = /^\s*(#{1,6}\s|>|[-*+]\s|\d+[.)]\s)/;

/** Whether a line starts something other than a paragraph, whatever is under it. */
export const startsBlock = (line: string): boolean => RULE.test(line) || BLOCK.test(line) || FENCE.test(line);

/** A table row's cells; \| is a bar in the text, not an edge. */
function cells(row: string): string[] {
  const bare = row.replace(/\\\|/g, '\u0002').trim().replace(/^\|/, '').replace(/\|$/, '');
  return bare.split('|').map((c) => c.replace(/\u0002/g, '|').trim());
}

/** How the line under a table's head (| --- | :-: |) aligns each column, or null where no table starts. */
export function columns(head: string, under: string | undefined): Align[] | null {
  if (!head.includes('|') || !under?.includes('|')) return null;
  const marks = cells(under);
  if (marks.length !== cells(head).length || !marks.every((m) => /^:?-+:?$/.test(m))) return null;
  return marks.map((m) => (m.endsWith(':') ? (m.startsWith(':') ? 'center' : 'right') : m.startsWith(':') ? 'left' : null));
}

/** Whether a line goes on with the paragraph above it. */
function isText(lines: string[], i: number): boolean {
  const line = lines[i]!;
  return !!line.trim() && !startsBlock(line) && !columns(line, lines[i + 1]);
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

/** A text as the blocks it's made of. */
export function readMarkdown(src: string): Block[] {
  // The control character is what cells() holds places with.
  return blocks(src.replace(/[\u0000-\u0002]/g, '').replace(/\r\n?/g, '\n').split('\n'));
}

function blocks(lines: string[], depth = 0): Block[] {
  // Lists and quotes this deep are no longer drawn, only their text.
  if (depth > 20) return lines.some((l) => l.trim()) ? [{ kind: 'paragraph', lines: lines.map((l) => readInline(l)), deep: true }] : [];
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i]!;
    const fence = FENCE.exec(line);
    if (fence) {
      const body: string[] = [];
      const end = new RegExp(`^\\s*\`{${fence[1]!.length},}\\s*$`);
      i++;
      while (i < lines.length && !end.test(lines[i]!)) body.push(lines[i++]!);
      i++;
      out.push({ kind: 'code', info: fence[2]!.trim(), text: body.join('\n') });
      continue;
    }
    if (!line.trim()) {
      i++;
      continue;
    }
    const h = /^ {0,3}(#{1,6})\s+(.*)$/.exec(line);
    if (h) {
      out.push({ kind: 'heading', level: h[1]!.length, text: readInline(h[2]!) });
      i++;
      continue;
    }
    // Before lists, since "- - -" starts like one.
    if (RULE.test(line)) {
      out.push({ kind: 'rule' });
      i++;
      continue;
    }
    const align = columns(line, lines[i + 1]);
    if (align) {
      const row = (text: string) => {
        const cs = cells(text);
        return align.map((_, c) => readInline(cs[c] ?? ''));
      };
      const rows = [row(line)];
      i += 2;
      while (i < lines.length && lines[i]!.trim() && !startsBlock(lines[i]!)) rows.push(row(lines[i++]!));
      out.push({ kind: 'table', align, rows });
      continue;
    }
    if (/^\s*>/.test(line)) {
      const body: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i]!)) body.push(lines[i++]!.replace(/^\s*>\s?/, ''));
      out.push({ kind: 'quote', inside: blocks(body, depth + 1) });
      continue;
    }
    const first = ITEM.exec(line);
    if (first) {
      const isOrdered = (mark: string) => /\d/.test(mark);
      const ordered = isOrdered(first[2]!);
      const edge = indent(line);
      const items: ListItem[] = [];
      for (let m: RegExpExecArray | null = first; m; ) {
        const task = /^\[( |x|X)\]\s+(.*)$/.exec(m[3]!);
        const item: ListItem = {
          done: task ? task[1] !== ' ' : null,
          lines: [readInline(task ? task[2]! : m[3]!)],
          inside: [],
        };
        i++;
        // Two columns in from the item's mark is inside the item: more of its text, then anything else.
        const within = () => i < lines.length && indent(lines[i]!) >= edge + 2;
        while (within() && isText(lines, i)) item.lines.push(readInline(lines[i++]!.trim()));
        const inside: string[] = [];
        while (within() || (i < lines.length && !lines[i]!.trim())) inside.push(lines[i++]!);
        const by = indent(inside.find((l) => l.trim()) ?? '');
        item.inside = blocks(inside.map((l) => outdent(l, by)), depth + 1);
        items.push(item);
        m = i < lines.length && !RULE.test(lines[i]!) ? ITEM.exec(lines[i]!) : null;
        if (m && isOrdered(m[2]!) !== ordered) m = null;
      }
      const mark = first[2]!.at(-1)!;
      out.push({ kind: 'list', ordered, start: ordered ? parseInt(first[2]!, 10) : 1, mark, items });
      continue;
    }
    // Always takes the line it's on, so nothing can hold the loop still.
    const para = [readInline(lines[i++]!)];
    while (i < lines.length && isText(lines, i)) para.push(readInline(lines[i++]!));
    out.push({ kind: 'paragraph', lines: para });
  }
  return out;
}

const TAG = { strong: 'strong', em: 'em', strike: 'del' } as const;

function inlineHtml(list: Inline[]): string {
  return list
    .map((x) => {
      switch (x.kind) {
        case 'text':
          return escapeHtml(x.text);
        case 'code':
          return `<code>${escapeHtml(x.text)}</code>`;
        case 'picture':
          return `<img data-file="${x.file}" alt="${escapeHtml(x.alt)}">`;
        case 'link':
          return `<a href="${escapeHtml(x.href)}" target="_blank" rel="noopener noreferrer">${inlineHtml(x.inside)}</a>`;
        default:
          return `<${TAG[x.kind]}>${inlineHtml(x.inside)}</${TAG[x.kind]}>`;
      }
    })
    .join('');
}

/** Markdown as safe HTML. */
export function renderMarkdown(src: string): string {
  return blocksHtml(readMarkdown(src));
}

function blocksHtml(list: Block[]): string {
  const lines = (ls: Inline[][]) => ls.map(inlineHtml).join('<br>');
  return list
    .map((b) => {
      switch (b.kind) {
        case 'heading':
          // mica's prose gives h1, h2 and h3 a size each, and h4 to h6 h3's.
          return `<h${b.level}>${inlineHtml(b.text)}</h${b.level}>`;
        case 'paragraph':
          return b.deep ? lines(b.lines) : `<p>${lines(b.lines)}</p>`;
        case 'rule':
          return '<hr>';
        case 'code':
          return `<pre><code>${escapeHtml(b.text)}</code></pre>`;
        case 'quote':
          return `<blockquote>${blocksHtml(b.inside)}</blockquote>`;
        case 'table': {
          const row = (tag: string, cs: Inline[][]) =>
            `<tr>${cs.map((c, n) => `<${tag}${b.align[n] === 'center' || b.align[n] === 'right' ? ` align="${b.align[n]}"` : ''}>${inlineHtml(c)}</${tag}>`).join('')}</tr>`;
          const [head, ...rest] = b.rows;
          return `<table><thead>${row('th', head!)}</thead>${rest.length ? `<tbody>${rest.map((r) => row('td', r)).join('')}</tbody>` : ''}</table>`;
        }
        case 'list': {
          const tag = b.ordered ? 'ol' : 'ul';
          return `<${tag}${b.start === 1 ? '' : ` start="${b.start}"`}>${b.items.map(itemHtml).join('')}</${tag}>`;
        }
      }
    })
    .join('');
}

function itemHtml(it: ListItem): string {
  const text = it.lines.map(inlineHtml).join('<br>') + blocksHtml(it.inside);
  return it.done === null ? `<li>${text}</li>` : `<li class="task"><input type="checkbox" disabled${it.done ? ' checked' : ''}> ${text}</li>`;
}
