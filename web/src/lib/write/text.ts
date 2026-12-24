// Markdown to what's on the page and back. Only what changed on the page
// changes in the text: the rest keeps the letters it was written with, so
// a note an agent wrote its own way isn't rewritten because he fixed a word.

import { Fragment, type Mark, type Node } from 'prosemirror-model';
import { CALLOUT, MATH_BLOCK, RULE, bareLink, columns, definition, isUnderline, noteKey, readInline, readMarkdown, startsBlock, type Block, type Inline, type ListItem, type Targets } from '../markdown';
import { lineDiff, weave } from '../merge';
import { alignOf, isSource, marks, nodes, schema } from './schema';

/** A text as it shows on the page. */
export function readDoc(text: string): Node {
  const blocks = readMarkdown(text).map(toNode);
  return nodes.doc.create(null, blocks.length ? blocks : [nodes.paragraph.create()]);
}

function toNode(b: Block): Node {
  switch (b.kind) {
    case 'heading':
      return nodes.heading.create({ level: b.level }, line(b.text));
    case 'paragraph':
      return nodes.paragraph.create(null, lines(b.text));
    case 'definition':
      return nodes.definition.create(null, schema.text(b.text));
    case 'footnote':
      return nodes.footnote.create({ label: b.label }, b.inside.length ? b.inside.map(toNode) : [nodes.paragraph.create()]);
    case 'quote':
      return nodes.blockquote.create({ callout: b.callout ?? null }, b.inside.length ? b.inside.map(toNode) : [nodes.paragraph.create()]);
    case 'code':
      return nodes.code_block.create({ info: b.info, dollars: b.dollars ?? null }, b.text ? schema.text(b.text) : null);
    case 'rule':
      return nodes.horizontal_rule.create();
    case 'list':
      return b.ordered
        ? nodes.ordered_list.create({ start: b.start, mark: b.mark }, b.items.map(toItem))
        : nodes.bullet_list.create({ mark: b.mark }, b.items.map(toItem));
    case 'table':
      return nodes.table.create(
        null,
        b.rows.map((row, r) => nodes.table_row.create(null, row.map((cell, c) => nodes.table_cell.create({ head: r === 0, align: b.align[c] }, line(cell))))),
      );
  }
}

function toItem(it: ListItem): Node {
  const inside = it.inside.map(toNode);
  // A box is always beside a line of text, even an empty one.
  if (!inside.length || (it.done !== null && inside[0]!.type !== nodes.paragraph)) inside.unshift(nodes.paragraph.create());
  return nodes.list_item.create({ done: it.done }, inside);
}

function lines(text: Inline[]): Node[] {
  // What goes on over a line's end is marked on both lines.
  const split = (list: Inline[]): Inline[][] => {
    const out: Inline[][] = [[]];
    for (const x of list) {
      if (x.kind === 'break') out.push([]);
      else if ('inside' in x) split(x.inside).forEach((inside, i) => (i ? out.push([{ ...x, inside }]) : out.at(-1)!.push({ ...x, inside })));
      else out.at(-1)!.push(x);
    }
    return out;
  };
  return split(text).flatMap((l, i) => (i ? [nodes.hard_break.create(), ...line(l)] : line(l)));
}

/** A line's text and pictures, without the spaces around it. */
function line(list: Inline[]): Node[] {
  const out: Node[] = [];
  const add = (xs: Inline[], on: readonly Mark[]) => {
    for (const x of xs) {
      if (x.kind === 'text') {
        if (x.text) out.push(schema.text(x.text, on));
      } else if (x.kind === 'math' || x.kind === 'note') out.push(schema.text(x.text, marks[x.kind].create().addToSet(on)));
      else if (x.kind === 'code') out.push(schema.text(x.text, marks.code.create().addToSet(on)));
      else if (x.kind === 'picture') out.push(nodes.picture.create({ file: x.file, alt: x.alt }, null, on));
      else if (x.kind === 'link') add(x.inside, marks.link.create({ href: x.href, title: (x.title ?? '').replace(/\s+/g, ' ').trim(), picture: !!x.picture }).addToSet(on));
      else if (x.kind !== 'break') add(x.inside, marks[x.kind].create().addToSet(on));
    }
  };
  add(list, []);
  return trim(Fragment.from(out));
}

/** Text and pictures without the spaces around them. */
export function trim(content: Fragment): Node[] {
  const out = [...content.content];
  const cut = (at: number, re: RegExp) => {
    const n = out.at(at);
    if (!n?.isText || !re.test(n.text!)) return false;
    const text = n.text!.replace(re, '');
    out.splice(at < 0 ? out.length + at : at, 1, ...(text ? [schema.text(text, n.marks)] : []));
    return !text;
  };
  while (cut(0, /^\s+/));
  while (cut(-1, /\s+$/));
  return out;
}

// ---- Writing

/** Where the [words] go that the page being written says so of. */
let targets: Targets = new Map();

export function targetsIn(doc: Node): Targets {
  const found = new Map<string, { href: string; title: string }>();
  doc.descendants((n) => {
    const d = n.type === nodes.definition ? definition(n.textContent) : null;
    if (d && !found.has(d.label)) found.set(d.label, d);
    if (n.type === nodes.footnote) found.set(noteKey(n.attrs.label as string), { href: '', title: '' });
    return !n.isTextblock;
  });
  return found;
}

/** The page as Markdown, all of it written one way. */
export function writeDoc(doc: Node): string {
  targets = targetsIn(doc);
  return blockLines(doc).join('\n');
}

/** $$x^2$$ alone in a paragraph, which reads as math of its own. */
const isMathLine = (n: Node): boolean => {
  const [only, more] = trim(n.content);
  return !more && !!only?.isText && !!marks.math.isInSet(only.marks) && !!MATH_BLOCK.exec(only.text!)?.[1];
};

const isList = (n: Node): boolean => n.type === nodes.bullet_list || n.type === nodes.ordered_list;
/** An empty line on the page is only room to write in. */
const isRoom = (n: Node): boolean => (n.type === nodes.paragraph || n.type === nodes.definition) && !n.textContent.trim() && !n.content.content.some((k) => k.type === nodes.picture);

function blockLines(parent: Node, skip = 0): string[] {
  const out: string[] = [];
  let last: Node | null = null;
  let number = 0;
  let mark = '';
  parent.forEach((n, _, i) => {
    if (i < skip || isRoom(n)) return;
    // Two lists of a kind with nothing between them read as one.
    const goesOn = last && isList(n) && last.type === n.type && last.attrs.mark === n.attrs.mark;
    // Definitions and short footnotes are kept together, as people write them.
    const isNext = last?.type === n.type && (n.type === nodes.definition || (n.type === nodes.footnote && last.childCount === 1));
    if (last && !goesOn && !isNext) out.push('');
    if (!goesOn) [number, mark] = [(n.attrs.start as number) ?? 1, n.attrs.mark as string];
    out.push(...(isList(n) ? listLines(n, number, mark) : write(n)));
    if (isList(n)) number += n.childCount;
    last = n;
  });
  return out;
}

function write(n: Node): string[] {
  switch (n.type) {
    case nodes.heading:
      // A # at its end would only close it.
      return [`${'#'.repeat(n.attrs.level as number)} ${inlineText(n.content.content, { guard: (l) => l.replace(/(^|\s)(#+)$/, '$1\\$2') })}`];
    case nodes.paragraph:
      return isMathLine(n) ? [n.textContent.trim()] : textLines(n);
    case nodes.definition: {
      const text = n.textContent.trim();
      return definition(text)?.end === text.length ? [text] : textLines(n);
    }
    case nodes.blockquote: {
      const callout = n.attrs.callout as string | null;
      const inside = blockLines(n);
      if (callout) {
        // Only text can go right under its first line.
        const isText = nodes.paragraph === n.content.content.find((k) => !isRoom(k))?.type && !/^[=-]/.test(inside[0]!);
        inside.unshift(`[!${callout.toUpperCase()}]`, ...(isText || !inside.length ? [] : ['']));
      } else if (inside.length && CALLOUT.test(inside[0]!)) inside[0] = asText(inside[0]!);
      return (inside.length ? inside : ['']).map((l) => (l ? `> ${l}` : '>'));
    }
    case nodes.footnote: {
      const [first = '', ...more] = blockLines(n);
      return [`[^${n.attrs.label as string}]: ${first}`, ...more.map((l) => (l ? `    ${l}` : ''))];
    }
    case nodes.code_block: {
      const { info, dollars } = n.attrs as { info: string; dollars: string | null };
      const text = n.textContent;
      // Dollars can't hold an empty line, or more dollars.
      if (dollars && info === 'math' && !/^\s*$|\n[ \t]*\n|^[ \t]*\n|\$/.test(text)) return dollars === 'line' && !text.includes('\n') ? [`$$${text.trim()}$$`] : ['$$', ...text.split('\n'), '$$'];
      const sign = info.includes('`') ? '~' : '`';
      const longest = Math.max(2, ...[...n.textContent.matchAll(sign === '`' ? /`+/g : /~+/g)].map((m) => m[0].length));
      const fence = sign.repeat(longest + 1);
      return [fence + info, ...n.textContent.split('\n'), fence];
    }
    case nodes.horizontal_rule:
      return ['---'];
    default:
      return tableLines(n);
  }
}

function listLines(list: Node, number: number, sign: string): string[] {
  const out: string[] = [];
  list.forEach((item, _, i) => {
    const mark = list.type === nodes.ordered_list ? `${number + i}${sign}` : sign;
    const pad = (l: string) => (l ? ' '.repeat(mark.length + 1) + l : '');
    const box = item.attrs.done === null ? '' : item.attrs.done ? '[x] ' : '[ ] ';
    let from = 0;
    while (from < item.childCount - 1 && isRoom(item.child(from))) from++;
    const first = item.child(from);
    const isText = first.type === nodes.paragraph;
    // Text that would read as a box or a rule is only text.
    const isOther = (l: string) => (box ? false : startsBlock(l) || /^\[[ xX]\](?:\s|$)/.test(l) || RULE.test(`${mark} ${l}`));
    const [text = '', ...more] = isText ? textLines(first, isOther) : [];
    const inside = blockLines(item, isText ? from + 1 : from);
    if (!isText && !box) {
      // Anything but text starts beside the mark too, unless they'd read as a rule together.
      const beside = !RULE.test(`${mark} ${inside[0]}`);
      out.push(beside ? `${mark} ${inside.shift()!}` : mark, ...inside.map(pad));
      return;
    }
    out.push(`${mark} ${box}${text}`, ...more.map(pad));
    // A list sits right under its item's text where it can; anything else gets a line between.
    if (inside.length && text && !/^(?:[-*+]|1[.)]) ./.test(inside[0]!)) out.push('');
    out.push(...inside.map(pad));
  });
  return out;
}

function tableLines(table: Node): string[] {
  const [head] = table.content.content;
  const rows = table.content.content.map((r) => {
    const cells = Array.from({ length: head!.childCount }, (_, c) => (c < r.childCount ? cellText(r.child(c)) : ''));
    return `| ${cells.join(' | ')} |`;
  });
  const under = head!.content.content.map((c) => ({ left: ':--', center: ':-:', right: '--:', none: '---' })[alignOf(c) ?? 'none']);
  return [rows[0]!, `| ${under.join(' | ')} |`, ...rows.slice(1)];
}

const cellText = (cell: Node): string => inlineText(cell.content.content, { cell: true });

/**
 * What's in a paragraph, a text for each of its lines, with a \ before what
 * would start something else. Blank lines at either end, and between, don't last.
 */
function textLines(p: Node, startsOther: (line: string) => boolean = startsBlock): string[] {
  const parts: Node[][] = [[]];
  p.forEach((n) => (n.type === nodes.hard_break ? parts.push([]) : parts.at(-1)!.push(n)));
  const write = (strict: boolean, marked = true): string[] => {
    const out: string[] = [];
    for (const part of marked ? parts : parts.map((ns) => ns.map((n) => n.mark([])))) {
      const above = out.at(-1);
      const isOther = (l: string) => (above === undefined ? startsOther(l) || !!definition(l) : startsBlock(l) || !!columns(above, l) || isUnderline(l));
      const l = inlineText(part, { guard: (l) => (isOther(l) ? asText(l) : l), strict });
      if (l) out.push(l);
    }
    // One can start on a line and go on on the next.
    if (out.length > 1 && definition(out.join('\n'))) out[0] = asText(out[0]!);
    return out;
  };
  // Each line reads right on its own; together, a mark on one could go with a mark on another.
  const together = (ls: string[]) => {
    const alone = ls.flatMap((l, i) => [...(i ? [nodes.hard_break.create()] : []), ...line(readInline(l, targets))]);
    return JSON.stringify(reading(lines(readInline(ls.join('\n'), targets)))) === JSON.stringify(reading(alone));
  };
  const out = [false, true].map((strict) => write(strict)).find((ls) => ls.length < 2 || together(ls)) ?? write(true, false);
  return out.length ? out : [''];
}

/** A line that would start something, as text. */
const asText = (l: string): string => (/^([`~*_])\1/.test(l) ? l.replace(/^[`~*_]+/, (run) => run.replace(/./g, '\\$&')) : l.replace(/^(\d+)?/, '$1\\'));

/** How text can be written: with a \ before its marks or not, italics with either mark, and a link's address bare. */
const WAYS = [true, false].flatMap((bare) => [false, true].flatMap((esc) => (['*', '_'] as const).map((em) => ({ bare, esc, em }))));
type Way = (typeof WAYS)[number];

/** A line of text and pictures as Markdown: the plainest that reads back as the same. */
function inlineText(content: readonly Node[], { cell = false, guard = (s) => s, strict = false }: { cell?: boolean; guard?: (s: string) => string; strict?: boolean } = {}): string {
  const all = settle(trim(Fragment.from(join(content.map((n) => n.mark(marks.literal.removeFromSet(n.marks)))))));
  if (!all.length) return '';
  // A bar in a cell is written \|, which cells() takes off before anything else.
  const put = (s: string) => guard(cell ? s.replace(/\|/g, '\\|') : s);
  const outCell = (s: string) => (cell ? s.replace(/\\\|/g, '|') : s);
  if (all.every((n) => n.isText && !n.marks.length && !/[\\`*_~[\]:<&@$]|\.[a-z]/i.test(n.text!))) return put(all.map((n) => n.text).join(''));
  // Markdown can't say every mix of marks, like italics for half a word: what it can't goes, and the words stay.
  for (const gone of [[], ['em'], ['em', 'strike', 'strong'], ['em', 'strike', 'strong', 'code', 'link', 'math', 'note']]) {
    const list = gone.length ? settle(join(all.map((n) => n.mark(n.marks.filter((m) => !gone.includes(m.type.name)))))) : all;
    const want = reading(list);
    for (const way of WAYS) {
      if (strict && !way.esc) continue;
      const s = put(inlineIn(list, way));
      if (reads(want, line(readInline(outCell(s), targets)))) return s;
    }
  }
  return put(inlineIn(join(all.map((n) => n.mark([]))), { bare: false, esc: true, em: '*' }));
}

/** Marks that say what a text is, not how it looks. */
const only = (m: Mark): boolean => m.type === marks.code || m.type === marks.math || m.type === marks.note;

/** The same text without a space's marks where the words beside it don't both have them, so no mark starts or ends on one. */
function settle(list: readonly Node[]): readonly Node[] {
  const isCode = (n: Node) => !!marks.code.isInSet(n.marks) || isSource(n);
  const bits = list.flatMap((n) => (n.isText && !isCode(n) ? [...n.text!.matchAll(/\s+|\S+/g)].map(([t]) => schema.text(t, n.marks)) : [n]));
  const blank = (n: Node | undefined) => !!n?.isText && !isCode(n) && !n.text!.trim();
  const out: Node[] = [];
  bits.forEach((n, i) => {
    if (!blank(n)) return void out.push(n);
    const before = out.at(-1);
    const after = bits.slice(i + 1).find((b) => !blank(b));
    out.push(n.mark((before?.marks ?? []).filter((m) => !only(m) && after && m.isInSet(after.marks) && m.isInSet(n.marks))));
  });
  return join(out);
}

/** Text next to text with the same marks as one. */
function join(list: readonly Node[]): Node[] {
  const out: Node[] = [];
  for (const n of list) {
    const last = out.at(-1);
    if (last?.isText && n.isText && last.sameMarkup(n)) out[out.length - 1] = schema.text(last.text! + n.text!, n.marks);
    else out.push(n);
  }
  return out;
}

/** Each letter and picture with its marks, to compare. Marks on a space don't show, so they don't count. */
function reading(list: readonly Node[]): { text: string; on: string }[] {
  const names = (n: Node, all: boolean) => n.marks.filter((m) => all || m.type === marks.link || only(m)).map((m) => m.type.name + (m.type === marks.link ? JSON.stringify(m.attrs) : '')).join();
  const out: { text: string; on: string }[] = [];
  const add = (text: string, on: string) => {
    const last = out.at(-1);
    if (last?.on === on) last.text += text;
    else out.push({ text, on });
  };
  for (const n of list) {
    if (n.type === nodes.hard_break) add('\n', '');
    else if (!n.isText) add(`\u0000${n.attrs.file as string}/${n.attrs.alt as string}\u0000`, names(n, true));
    else for (const [part] of n.text!.matchAll(/\s+|\S+/g)) add(part, names(n, !!part.trim()));
  }
  return out;
}

/** Whether what was read is what was wanted. An address left as text becomes a link, which is fine. */
function reads(want: { text: string; on: string }[], got: readonly Node[]): boolean {
  const links = want.some((w) => w.on.includes('link'));
  const same = (list: { text: string; on: string }[]) => list.length === want.length && list.every((g, i) => g.text === want[i]!.text && g.on === want[i]!.on);
  if (same(reading(got))) return true;
  return !links && same(reading(got.map((n) => (n.isText ? n.mark(n.marks.filter((m) => m.attrs.href !== bareLink(n.text!))) : n))));
}

function inlineIn(list: readonly Node[], way: Way): string {
  const sign = { strong: '**', em: way.em, strike: '~~' } as Record<string, string>;
  let out = '';
  const open: Mark[] = [];
  const close = (to: number) => {
    while (open.length > to) {
      const m = open.pop()!;
      out += m.type === marks.link ? `](${addressIn(m)})` : sign[m.type.name];
    }
  };
  list.forEach((n, i) => {
    const text = n.isText ? n.text! : '';
    const bare = way.bare && n.marks.some((m) => m.type === marks.link && m.attrs.href === bareLink(text) && !m.attrs.title && !m.attrs.picture) && !sameLink(list[i - 1], n) && !sameLink(list[i + 1], n);
    const on = n.marks.filter((m) => !only(m) && !(bare && m.type === marks.link));
    let keep = 0;
    while (keep < open.length && open[keep]!.isInSet(on)) keep++;
    close(keep);
    // A link goes around the rest, then what goes on longest.
    const link = on.find((m) => m.type === marks.link);
    const end = (m: Mark) => {
      let k = i;
      while (k < list.length && m.isInSet(list[k]!.marks) && (!link || link.isInSet(list[k]!.marks))) k++;
      return m === link ? Infinity : k;
    };
    for (const m of on.filter((m) => !m.isInSet(open)).sort((a, b) => (end(a) === end(b) ? 0 : end(b) - end(a)))) {
      out += m.type === marks.link ? (m.attrs.picture ? '![' : '[') : sign[m.type.name];
      open.push(m);
    }
    out += !n.isText ? pictureIn(n) : isSource(n) ? text : marks.code.isInSet(n.marks) ? codeText(text) : escaped(text, way.esc && !bare);
  });
  close(0);
  return out;
}

const sameLink = (a: Node | undefined, b: Node): boolean => {
  const m = b.marks.find((x) => x.type === marks.link);
  return !!a && !!m && m.isInSet(a.marks);
};

/** What's in a link's brackets: where it goes, and its title. */
function addressIn(m: Mark): string {
  const { href, title } = m.attrs as { href: string; title: string };
  let to = href.replace(/\\/g, '\\\\').replace(/&(?=#?\w+;)/g, '\\&');
  // Brackets in it have to be in pairs, and not many deep.
  if (!/^(?:[^()]|\([^()]*\))*$/.test(to)) to = `<${to}>`;
  return title ? `${to} "${title.replace(/["\\]|&(?=#?\w+;)/g, '\\$&')}"` : to;
}

function escaped(text: string, all: boolean): string {
  if (!all) return text;
  // A ! right before a link would make it a picture, a < could start a tag, and an & could be &copy;.
  const out = text.replace(/[\\`*_~$[\]]|!$|<(?=[a-z/!?])|&(?=#?\w+;)/gi, '\\$&');
  // An address that isn't a link.
  return out.replace(/(^|[\s(])([^\s(]+)/g, (as, before: string, word: string) => (readInline(word)[0]?.kind === 'link' ? before + word.replace(/:(?=\/\/)|[.@]/, '\\$&') : as));
}

function codeText(text: string): string {
  const longest = Math.max(0, ...[...text.matchAll(/`+/g)].map((m) => m[0].length));
  // A space at both ends would be taken for one that isn't its own.
  if (!longest) return /^ .*[^ ].* $/.test(text) ? `\` ${text} \`` : `\`${text}\``;
  const run = '`'.repeat(longest + 1);
  return `${run} ${text} ${run}`;
}

const pictureIn = (n: Node): string => `![${(n.attrs.alt as string).replace(/\n/g, ' ').replace(/[\\`*_~<&$[\]]/g, '\\$&')}](slate-file:${n.attrs.file as string})`;

// ---- Keeping his own way of writing it

/** What a line says, whichever way it's written, so his and writeDoc's are matched up. */
const gist = (l: string): string => l.toLowerCase().replace(/[\s\\]/g, '').replace(/_/g, '*').replace(/-+/g, '-').replace(/^(#+[^#]+)#+$/, '$1');

/**
 * The text for the page as it is now. `text` is what it was read from or
 * last written as, and `was` how writeDoc put the page then. What he didn't
 * touch comes from `text`, letter for letter.
 */
export function keepText(text: string, was: string, now: string): string {
  if (now === was) return text;
  if (!now) return '';
  const windows = text.includes('\r\n');
  const all = text.replace(/\r\n?/g, '\n');
  // Empty lines around it aren't on the page, so they can't be told from new ones there.
  const lead = /^(?:[ \t]*\n)*/.exec(all)![0];
  const own = all.slice(lead.length).trimEnd();
  const tail = all.slice(lead.length + own.length);
  const back = (s: string) => (windows ? (lead + s + tail).replace(/\n/g, '\r\n') : lead + s + tail);
  const right = (s: string) => writeDoc(readDoc(s)) === now;
  const base = was.split('\n');
  const his = lineDiff(base, own.split('\n'), gist);
  const edits = lineDiff(base, now.split('\n'));
  // Nearest an edit first: that's where the two ways of writing can get in each other's way.
  const near = (h: { from: number; to: number }) => Math.min(...edits.map((e) => Math.max(0, h.from - e.to, e.from - h.to)));
  const order = [...his].sort((a, b) => near(a) - near(b));
  for (let drop = 0; drop < order.length; drop = drop ? drop * 2 : 1) {
    const left = new Set(order.slice(drop));
    const out = weave(base, edits, his.filter((h) => left.has(h))).join('\n');
    if (right(out)) return back(out);
  }
  return back(now);
}
