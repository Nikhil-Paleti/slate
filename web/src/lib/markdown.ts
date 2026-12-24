// Markdown for descriptions and notes, read into a tree that the page
// editor and this file's HTML both use, so a text looks the same wherever
// it shows. The HTML escapes everything and only ever adds its own tags, so
// whatever a task says (or an agent wrote into it) can't run script or load
// anything. Links must be http, https or mailto, and open in a new tab
// without a referrer. One to github.com/… goes to https://github.com/….
//
// Covers what GitHub does (gfm.test.ts goes through its standard): headings,
// - and 1. lists with anything in them, - [ ] task lists, > quotes,
// ``` and set-in code blocks, `code`, **bold**, *italic*, ~~strike~~, [links](https://…),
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
  inside: Block[];
}

export type Align = 'left' | 'center' | 'right' | null;

export type Block =
  | { kind: 'heading'; level: number; text: Inline[] }
  | { kind: 'paragraph'; lines: Inline[][] }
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

/** The line code starts on: three backticks or tildes or more, and what language it is. */
const FENCE = /^(`{3,})([^`]*)$|^(~{3,})(.*)$/;
const HEADING = /^(#{1,6})(?:[ \t]+(.*?))??(?:[ \t]+#+)?[ \t]*$/;
/** Under a paragraph, it makes that a heading. */
const UNDERLINE = /^(?:=+|-+)[ \t]*$/;
const BULLET = /^[-*+](?=[ \t]|$)/;
const NUMBER = /^(\d{1,9})([.)])(?=[ \t]|$)/;

/** Whether a line starts something other than a paragraph, whatever is under it. */
export function startsBlock(line: string): boolean {
  const l = line.trimStart();
  return RULE.test(l) || HEADING.test(l) || FENCE.test(l) || l.startsWith('>') || BULLET.test(l) || NUMBER.test(l);
}

/** Whether a line under a paragraph makes that a heading. */
export const isUnderline = (line: string): boolean => UNDERLINE.test(line.trim());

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

/** How far in a line starts when it goes on from column `col`; a tab reaches the next fourth one. */
function indent(line: string, col = 0): number {
  let n = 0;
  for (const c of line) {
    if (c === '\t') n += 4 - ((col + n) % 4);
    else if (c === ' ') n++;
    else break;
  }
  return n;
}

const unspaced = (line: string): string => line.replace(/^[ \t]+/, '');

/** What's left of a line on its way through the quotes and items around it, and the column it goes on from. */
class Line {
  private col = 0;

  constructor(public rest: string) {}

  /** How far in it starts. */
  get in(): number {
    return indent(this.rest, this.col);
  }

  get blank(): boolean {
    return !unspaced(this.rest);
  }

  /** Takes off this many columns of space, or as many as there are. */
  space(n: number): void {
    while (n > 0 && /^[ \t]/.test(this.rest)) {
      const wide = this.rest[0] === ' ' ? 1 : 4 - (this.col % 4);
      // What's left of a tab is as many spaces.
      this.rest = ' '.repeat(Math.max(0, wide - n)) + this.rest.slice(1);
      this.col += Math.min(wide, n);
      n -= wide;
    }
  }

  /** Takes off its first letters. */
  take(n: number): void {
    this.rest = this.rest.slice(n);
    this.col += n;
  }
}

/** The text itself, or a quote or an item in it that lines still go into. */
interface Open {
  kind: 'text' | 'quote' | 'item';
  inside: Block[];
  /** An item's: how far in its mark is, and its text. */
  edge?: number;
  offset?: number;
  ordered?: boolean;
}

/** The paragraph, code or table that lines go into now. */
type Leaf =
  | { kind: 'paragraph'; into: Open; lines: string[] }
  | { kind: 'fence'; into: Open; lines: string[]; info: string; end: RegExp; in: number }
  | { kind: 'code'; into: Open; lines: string[] }
  | { kind: 'table'; into: Open; align: Align[]; rows: Inline[][][] };

/** Quotes and items this deep are no longer drawn, only their text. */
const DEEPEST = 20;

/** A text as the blocks it's made of. */
export function readMarkdown(src: string): Block[] {
  const doc: Open = { kind: 'text', inside: [] };
  /** What lines go into now, outermost first, and the text that isn't in it yet. */
  const now: { open: Open[]; leaf: Leaf | null } = { open: [doc], leaf: null };

  const close = () => {
    const { leaf } = now;
    now.leaf = null;
    if (!leaf || leaf.kind === 'table') return;
    if (leaf.kind === 'paragraph') return void leaf.into.inside.push({ kind: 'paragraph', lines: leaf.lines.map((l) => readInline(l)) });
    if (leaf.kind === 'code') while (!leaf.lines.at(-1)!.trim()) leaf.lines.pop();
    leaf.into.inside.push({ kind: 'code', info: leaf.kind === 'fence' ? leaf.info : '', text: leaf.lines.join('\n') });
  };

  const read = (line: Line): void => {
    const deep = matching(line, now);
    const all = deep === now.open.length;

    if (all && now.leaf?.kind === 'fence') {
      if (line.in <= 3 && now.leaf.end.test(unspaced(line.rest))) close();
      else {
        line.space(now.leaf.in);
        now.leaf.lines.push(line.rest);
      }
      return;
    }
    if (all && now.leaf?.kind === 'code' && (line.blank || line.in > 3)) {
      line.space(4);
      now.leaf.lines.push(line.rest);
      return;
    }

    // Whatever this line isn't in ends once something new starts.
    let isNew = false;
    const start = (): Block[] => {
      if (!isNew) {
        close();
        now.open.length = deep;
      }
      isNew = true;
      return now.open.at(-1)!.inside;
    };

    while (!line.blank && !(now.leaf?.kind === 'paragraph' && line.in > 3)) {
      const into = () => now.open.at(-1)!;
      if (line.in > 3) {
        start();
        line.space(4);
        now.leaf = { kind: 'code', into: into(), lines: [line.rest] };
        return;
      }
      const rest = unspaced(line.rest);
      const canOpen = now.open.length <= DEEPEST;
      if (rest.startsWith('>') && canOpen) {
        const inside: Block[] = [];
        start().push({ kind: 'quote', inside });
        now.open.push({ kind: 'quote', inside });
        quoted(line);
        continue;
      }
      const heading = HEADING.exec(rest);
      if (heading) {
        start().push({ kind: 'heading', level: heading[1]!.length, text: readInline(heading[2] ?? '') });
        return;
      }
      const fence = FENCE.exec(rest);
      if (fence) {
        const mark = (fence[1] ?? fence[3])!;
        start();
        now.leaf = { kind: 'fence', into: into(), lines: [], info: (fence[2] ?? fence[4])!.trim(), end: new RegExp(`^${mark[0]}{${mark.length},}[ \\t]*$`), in: line.in };
        return;
      }
      /** The paragraph this is right under. */
      const above = all && !isNew && now.leaf?.kind === 'paragraph' ? now.leaf : null;
      const align = above && columns(above.lines.at(-1)!, rest);
      if (align) {
        const rows = [row(above.lines.pop()!, align)];
        if (!above.lines.length) now.leaf = null;
        start().push({ kind: 'table', align, rows });
        now.leaf = { kind: 'table', into: into(), align, rows };
        return;
      }
      if (above && UNDERLINE.test(rest)) {
        now.leaf = null;
        start().push({ kind: 'heading', level: rest[0] === '=' ? 1 : 2, text: readInline(above.lines.map((l) => l.trim()).join(' ')) });
        return;
      }
      // Before lists, since "- - -" starts like one.
      if (RULE.test(rest)) {
        start().push({ kind: 'rule' });
        return;
      }
      const number = NUMBER.exec(rest);
      const mark = number?.[0] ?? BULLET.exec(rest)?.[0];
      if (!mark || !canOpen) break;
      // In the middle of a paragraph, a number that isn't 1 is more often a year.
      if (above && (!rest.slice(mark.length).trim() || (number && Number(number[1]) !== 1))) break;
      const { open, hasBox } = itemIn(start(), line, mark, number ? Number(number[1]) : null);
      now.open.push(open);
      // After a box there's only text.
      if (hasBox) break;
    }

    if (line.blank) start();
    // Further out than the paragraph it's under, it still goes on with that.
    else if (now.leaf?.kind === 'paragraph') now.leaf.lines.push(unspaced(line.rest));
    else if (all && now.leaf?.kind === 'table') now.leaf.rows.push(row(line.rest, now.leaf.align));
    else {
      start();
      now.leaf = { kind: 'paragraph', into: now.open.at(-1)!, lines: [unspaced(line.rest)] };
    }
  };

  // The control characters are what cells() holds places with.
  for (const text of src.replace(/[\u0000-\u0002]/g, '').replace(/\r\n?/g, '\n').split('\n')) read(new Line(text));
  close();
  return doc.inside;
}

/** How many of the open quotes and items a line is in. Takes off what puts it there. */
function matching(line: Line, { open, leaf }: { open: Open[]; leaf: Leaf | null }): number {
  let deep = 1;
  for (; deep < open.length; deep++) {
    const o = open[deep]!;
    if (o.kind === 'quote') {
      if (line.in > 3 || !unspaced(line.rest).startsWith('>')) break;
      quoted(line);
    } else if (line.blank) {
      // An item's text can start on the line under its mark, but no further down.
      if (!o.inside.length && leaf?.into !== o) break;
    } else {
      // Under "1. a", two spaces are often enough for whoever wrote it.
      if (o.ordered && line.in < o.offset! && line.in >= o.edge! + 2 && BULLET.test(unspaced(line.rest))) o.offset = line.in;
      if (line.in < o.offset!) break;
      line.space(o.offset!);
    }
  }
  return deep;
}

/** Takes off a quote's mark, and the space after it. */
function quoted(line: Line): void {
  line.space(3);
  line.take(1);
  line.space(1);
}

/** The item that starts here, put in the list it goes on with or in a new one. */
function itemIn(inside: Block[], line: Line, mark: string, number: number | null): { open: Open; hasBox: boolean } {
  const edge = line.in;
  line.space(edge);
  line.take(mark.length);
  // Five spaces or more after it: the item starts with code.
  const gap = line.blank || line.in > 4 ? 1 : line.in;
  line.space(gap);
  const box = /^\[([ xX])\](?:[ \t]+|$)/.exec(line.rest);
  if (box) line.take(box[0].length);
  const item: ListItem = { done: box ? box[1] !== ' ' : null, inside: [] };
  const [ordered, sign] = [number !== null, mark.at(-1)!];
  const last = inside.at(-1);
  if (last?.kind === 'list' && last.ordered === ordered && last.mark === sign) last.items.push(item);
  else inside.push({ kind: 'list', ordered, start: number ?? 1, mark: sign, items: [item] });
  return { open: { kind: 'item', inside: item.inside, edge, offset: edge + mark.length + gap, ordered }, hasBox: !!box };
}

function row(text: string, align: Align[]): Inline[][] {
  const cs = cells(text);
  return align.map((_, c) => readInline(cs[c] ?? ''));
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
          return `<p>${lines(b.lines)}</p>`;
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
  // An item's own text is one with it.
  const [first] = it.inside;
  const text = first?.kind === 'paragraph' ? first.lines.map(inlineHtml).join('<br>') + blocksHtml(it.inside.slice(1)) : blocksHtml(it.inside);
  return it.done === null ? `<li>${text}</li>` : `<li class="task"><input type="checkbox" disabled${it.done ? ' checked' : ''}> ${text}</li>`;
}
