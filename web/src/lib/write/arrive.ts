// A text that changed somewhere else while it's open here, by an agent or
// on another device: put together with what he typed, and shown without
// moving his cursor.

import type { Node } from 'prosemirror-model';
import type { EditorState, Transaction } from 'prosemirror-state';
import { diff, merge } from '../merge';
import { nodes } from './schema';

/** How long after a text is replaced here an edit made from it may still arrive. An agent reads, thinks and then writes. */
const LAG_MS = 2 * 60 * 1000;
/** How lately he has typed for his words to stand over ones that arrive. */
const TYPING_MS = 10 * 1000;

/** The texts this page had while it's been open, to tell which one an edit was made from. */
export class Versions {
  private list: { text: string; since: number }[];

  constructor(text: string) {
    this.list = [{ text, since: 0 }];
  }

  get last(): string {
    return this.list.at(-1)!.text;
  }

  add(text: string, now: number): void {
    if (text === this.last) return;
    this.list.push({ text, since: now });
    // One that was replaced long ago is nobody's starting point any more.
    while (this.list.length > 1 && this.list[1]!.since < now - LAG_MS) this.list.shift();
  }

  /**
   * His page as `mine` with what `theirs` changed. One of the texts from
   * before, exactly, is someone putting it back, as History's Undo does.
   */
  settle(mine: string, theirs: string, { unsaved, typed, now }: { unsaved: boolean; typed: number; now: number }): string {
    let from = this.last;
    if (!this.list.some((v) => v.text === theirs)) {
      let i = this.list.length - 1;
      while (i > 0 && this.list[i]!.since > now - LAG_MS && !knows(theirs, this.list[i - 1]!.text, this.list[i]!.text)) i--;
      from = this.list[i]!.text;
    }
    return merge(from, mine, theirs, { keep: unsaved || typed > now - TYPING_MS ? 'mine' : 'theirs', both: true });
  }
}

/** Whether a text was made knowing that `was` had become `is`: it has a line that was new then, or none of what was taken out. */
function knows(text: string, was: string, is: string): boolean {
  const lines = (t: string) => new Set(t.split('\n').map((l) => l.trim()).filter(Boolean));
  const [have, before, after] = [lines(text), lines(was), lines(is)];
  const added = [...after].filter((l) => !before.has(l));
  return added.length ? added.some((l) => have.has(l)) : [...before].every((l) => after.has(l) || !have.has(l));
}

const isRoom = (n: Node): boolean => n.type === nodes.paragraph && !n.childCount;
const key = (n: Node): string => JSON.stringify(n.toJSON());

/** Makes the page `want`, touching only what differs, so a cursor anywhere else stays where it is. */
export function show(state: EditorState, want: Node): Transaction {
  const tr = state.tr.setMeta('addToHistory', false);
  morph(tr, state.doc, 0, want);
  return tr;
}

/** Changes what's in a block, which starts at `start`, to what's in `want`. From the end back, so the places before stay right. */
function morph(tr: Transaction, node: Node, start: number, want: Node): void {
  if (node.isTextblock) return letters(tr, node, start, want);
  // Empty lines on the page are only room to write in: they're left alone.
  const isPage = node.type === nodes.doc;
  const have: { node: Node; at: number }[] = [];
  node.forEach((n, at) => void ((isPage && isRoom(n)) || have.push({ node: n, at: start + at })));
  const next = want.content.content.filter((n) => !(isPage && isRoom(n)));
  if (!have.length || !next.length) {
    if (have.length || next.length) tr.replaceWith(start, start + node.content.size, want.content);
    return;
  }
  const end = (h: { node: Node; at: number }) => h.at + h.node.nodeSize;
  let j = next.length;
  let i = have.length;
  for (const h of diff(have.map((x) => key(x.node)), next.map(key)).reverse()) {
    j -= i - h.to;
    const put = next.slice(j - h.lines.length, j);
    j -= h.lines.length;
    i = h.from;
    // The last ones in place of each other, and the rest in or out before them.
    const both = Math.min(put.length, h.to - h.from);
    for (let k = 1; k <= both; k++) {
      const [old, now] = [have[h.to - k]!, put[put.length - k]!];
      if (old.node.type !== now.type || old.node.isAtom) tr.replaceWith(old.at, end(old), now);
      else {
        morph(tr, old.node, old.at + 1, now);
        if (!old.node.sameMarkup(now)) tr.setNodeMarkup(old.at, null, now.attrs);
      }
    }
    const [from, to] = [h.from, h.to - both];
    if (from < to) tr.delete(have[from]!.at, end(have[to - 1]!));
    else if (put.length > both) tr.insert(from ? end(have[from - 1]!) : start, put.slice(0, put.length - both));
  }
}

/** One line for another, from the first letter that differs to the last. */
function letters(tr: Transaction, node: Node, start: number, want: Node): void {
  const from = node.content.findDiffStart(want.content);
  if (from === null) return;
  let { a, b } = node.content.findDiffEnd(want.content)!;
  const over = from - Math.min(a, b);
  if (over > 0) (a += over), (b += over);
  tr.replace(start + from, start + a, want.slice(from, b));
}
