// Addresses on the page are links as soon as they're written, as they are
// when the text is read.

import type { Node } from 'prosemirror-model';
import { Plugin } from 'prosemirror-state';
import { bareLink, readInline } from '../markdown';
import { marks } from './schema';

const linkOf = (n: Node) => n.marks.find((m) => m.type === marks.link);

/** Links the addresses in the lines that changed. One he's still writing waits until he's past it; one he's changing goes where it now says. */
export const autoLinks = new Plugin({
  appendTransaction(trs, old, state) {
    if (!trs.some((t) => t.docChanged)) return null;
    const start = old.doc.content.findDiffStart(state.doc.content);
    if (start === null) return null;
    const { a: endWas, b: end } = old.doc.content.findDiffEnd(state.doc.content)!;
    const moved = (at: number, side: number) => trs.reduce((p, t) => t.mapping.map(p, side), at);
    const { from: cursor, empty } = state.selection;
    const tr = state.tr;
    // The line above too: Enter ends an address there.
    const [from, to] = [Math.max(0, Math.min(start, end) - 2), Math.min(state.doc.content.size, Math.max(start, end) + 1)];
    /** Where the links are now that were only their address before. */
    const were: [number, number][] = [];
    old.doc.nodesBetween(Math.min(from, start), Math.min(old.doc.content.size, Math.max(start, endWas) + 1), (n, pos) => {
      if (n.isText && linkOf(n) && bareLink(n.text!) === linkOf(n)!.attrs.href) were.push([moved(pos, -1), moved(pos + n.nodeSize, 1)]);
    });
    /** Only its address, whole or half changed. */
    const isBare = (n: Node, at: number) => n.isText && (bareLink(n.text!) === linkOf(n)!.attrs.href || were.some(([a, b]) => a <= at && at < b));
    state.doc.nodesBetween(from, to, (block, pos) => {
      if (!block.isTextblock) return true;
      if (block.type.spec.code ) return false;
      // Code, pictures and links with words of their own are spaces here, so the places stay right.
      let text = '';
      block.forEach((n, at) => void (text += n.isText && !marks.code.isInSet(n.marks) && !marks.math.isInSet(n.marks) && (!linkOf(n) || isBare(n, pos + 1 + at)) ? n.text! : ' '.repeat(n.nodeSize)));
      const done: number[] = [];
      for (const m of text.matchAll(/(?<![^\s(])[a-z0-9][^\s<>"'()`]*[./][^\s<>"'()`]+/gi)) {
        const [first] = readInline(m[0]);
        if (first?.kind !== 'link' || !first.bare) continue;
        const at = pos + 1 + m.index;
        const { length } = (first.inside[0] as { text: string }).text;
        done.push(at);
        const link = marks.link.create({ href: first.href });
        let was = false;
        let right = true;
        state.doc.nodesBetween(at, at + length, (n) => {
          if (!n.isText) return;
          was ||= !!linkOf(n);
          right &&= link.isInSet(n.marks);
        });
        if (right || (!was && empty && cursor > at && cursor <= at + m[0].length)) continue;
        tr.removeMark(at, at + m[0].length, marks.link).addMark(at, at + length, link);
      }
      // One he has taken apart is only text again.
      block.forEach((n, at) => {
        const start = pos + 1 + at;
        if (linkOf(n) && isBare(n, start) && !bareLink(n.text!) && !done.some((d) => d <= start && start < d + n.nodeSize)) tr.removeMark(start, start + n.nodeSize, marks.link);
      });
      return false;
    });
    return tr.docChanged ? tr : null;
  },
});
