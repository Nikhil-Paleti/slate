// Turns the marks he types into what they stand for as soon as they're
// whole. The reader says when that is, so what he types always looks the
// way the same text does when it's opened.

import { InputRule, undoInputRule } from 'prosemirror-inputrules';
import type { Mark, Node } from 'prosemirror-model';
import type { EditorState, Transaction } from 'prosemirror-state';
import { PUNCTUATION, letterNamed, readInline, type Inline, type Place } from '../markdown';
import { marks, nodes } from './schema';
import { targetsIn } from './text';

/** Stands in for what's on the page already, letter for letter: nothing in it is read. */
const DONE = '\ue000';

/** What he wrote in this block before the cursor, as Markdown. */
export function sourceOf(block: Node, to: number): string {
  let out = '';
  block.forEach((n) => {
    if (n.type === nodes.hard_break) out += '\n';
    else out += n.isText && !n.marks.some((m) => m.type === marks.code || m.type === marks.link || m.type === marks.literal) ? n.text! : DONE.repeat(n.nodeSize);
  });
  return out.slice(0, to);
}

const markOf = (x: Inline): Mark | null => {
  switch (x.kind) {
    case 'strong':
    case 'em':
    case 'strike':
    case 'code':
      return marks[x.kind].create();
    case 'link':
      return marks.link.create({ href: x.href, title: x.title ?? '', picture: !!x.picture });
    default:
      return null;
  }
};

/** What a text says from its last mark, if that made something whole. */
function finished(src: string, state: EditorState): (Inline & { at: Place }) | null {
  // In code that isn't closed yet, marks are only letters.
  const ticks = src.endsWith('`') ? src.replace(/`+$/, '') : src;
  const last = readInline(src, targetsIn(state.doc)).at(-1);
  if (!last || !('at' in last) || !last.at || last.at.to !== src.length) return null;
  const { from } = last.at;
  if (openMath(src.slice(0, last.kind === 'code' ? from : undefined))) return null;
  if (openCode(ticks.slice(0, last.kind === 'code' ? from : undefined))) return null;
  // **bold* may still become **bold**.
  if (last.kind !== 'link' && last.kind !== 'picture' && src[from - 1] === src[from] && src[from - 2] !== '\\') return null;
  return last as Inline & { at: Place };
}

/** Whether math starts in a text and doesn't end: a $ right against something, with no words after it yet. */
function openMath(src: string): boolean {
  const from = /(?:^|[^\\\w$])(\$\$?)(?![\s$])([^$]*)$/.exec(src);
  return !!from && !/^\d[\d.,]*[kmb]?(?:[\s,;:)]|$)/i.test(from[2]!) && !/(?:^|\s)[a-z]{3,}(?:\s|$)/i.test(from[2]!);
}

/** Whether code starts in a text and doesn't end. */
function openCode(src: string): boolean {
  const runs = [...src.replace(/\\[\\`]/g, '  ').matchAll(/`+/g)].map((m) => m[0].length);
  while (runs.length) {
    const end = runs.indexOf(runs[0]!, 1);
    if (end < 0) return true;
    runs.splice(0, end + 1);
  }
  return false;
}

export const inlineRule = new InputRule(
  /[!-/:-@[-`{-~]$/,
  (state, [typed], _, end) => {
    const $end = state.doc.resolve(end);
    if ($end.parent.type.spec.code || $end.parent.type === nodes.definition) return null;
    const start = $end.start();
    const src = sourceOf($end.parent, $end.parentOffset) + typed;
    const letters = openMath(src);
    if (!letters && src.at(-2) === '\\' && PUNCTUATION.test(typed) && !openCode(src.slice(0, -2))) {
      return state.tr.replaceWith(end - 1, end, state.schema.text(typed, marks.literal.create().addToSet($end.marks())));
    }
    const named = typed === ';' && !letters ? /&#?\w+;$/.exec(src)?.[0] : undefined;
    const letter = named && !openCode(src) ? letterNamed(named) : null;
    if (letter) return state.tr.replaceWith(end - named!.length + 1, end, state.schema.text(letter, marks.literal.create().addToSet($end.marks())));
    const found = /[*_~`)>\]]/.test(typed) ? finished(src, state) : null;
    return found && put(state.tr, found, start, end);
  },
  { inCodeMark: false },
);

/** Takes away the marks of what's finished, and of all in it, and shows what they stood for. */
function put(tr: Transaction, whole: Inline & { at: Place }, start: number, end: number): Transaction {
  const cuts: [number, number][] = [];
  const see = (x: Inline) => {
    if (!('at' in x) || !x.at) return;
    const { from, to, opens, closes } = x.at;
    const mark = markOf(x);
    // The letter just typed isn't on the page yet.
    if (mark) tr.addMark(start + from + opens, Math.min(end, start + to - closes), mark).removeStoredMark(mark);
    cuts.push([start + from, start + from + opens], [start + to - closes, Math.min(end, start + to)]);
    if ('inside' in x) x.inside.forEach(see);
  };
  if (whole.kind === 'picture') return tr.replaceWith(start + whole.at.from, end, nodes.picture.create({ file: whole.file, alt: whole.alt }));
  see(whole);
  for (const [from, to] of cuts.sort((a, b) => b[0] - a[0])) tr.delete(from, to);
  // What comes next is outside of it.
  const now = 'inside' in whole || whole.kind === 'code' ? markOf(whole) : null;
  return now ? tr.setStoredMarks((tr.storedMarks ?? tr.selection.$from.marks()).filter((m) => m.type !== marks.code && !typesIn(whole).includes(m.type.name))) : tr;
}

const typesIn = (x: Inline): string[] => [x.kind, ...('inside' in x ? x.inside.flatMap(typesIn) : [])];

/** The next letter can show that marks weren't what they seemed: _private_ is slanted, and _private_name is a name. */
export const secondThoughts = new InputRule(/[^\s]$/, (state, [typed]) => {
  let tr: Transaction | undefined;
  undoInputRule(state, (was) => (tr = was));
  if (!tr) return null;
  const { $from } = tr.selection;
  const src = sourceOf($from.parent, $from.parentOffset);
  if (!/(^|[^\\])[*_~]$/.test(src) || !$from.parent.isTextblock) return null;
  const endsThere = (x: Inline): boolean => ('at' in x && x.at?.to === src.length) || ('inside' in x && x.inside.some(endsThere));
  return readInline(src + typed, targetsIn(state.doc)).some(endsThere) ? null : tr.insertText(typed);
});
