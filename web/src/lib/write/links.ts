// Addresses on the page are links as soon as they're written, as they are
// when the text is read.

import type { Node } from 'prosemirror-model';
import { Plugin } from 'prosemirror-state';
import { readInline } from '../markdown';
import { marks } from './schema';

const linkOf = (n: Node) => n.marks.find((m) => m.type === marks.link);

/** A link that is only its address, whole or half changed. */
function isBare(n: Node): boolean {
  const href = linkOf(n)?.attrs.href as string | undefined;
  return !!href && n.isText && /^https?:\/\/\S/.test(n.text!) && (href.startsWith(n.text!) || n.text!.startsWith(href));
}

/** Links the addresses in the lines that changed. One he's still writing waits until he's past it; one he's changing goes where it now says. */
export const autoLinks = new Plugin({
  appendTransaction(trs, old, state) {
    if (!trs.some((t) => t.docChanged)) return null;
    const start = old.doc.content.findDiffStart(state.doc.content);
    if (start === null) return null;
    const end = old.doc.content.findDiffEnd(state.doc.content)!.b;
    const { from: cursor, empty } = state.selection;
    const tr = state.tr;
    // The line above too: Enter ends an address there.
    const [from, to] = [Math.max(0, Math.min(start, end) - 2), Math.min(state.doc.content.size, Math.max(start, end) + 1)];
    state.doc.nodesBetween(from, to, (block, pos) => {
      if (!block.isTextblock) return true;
      if (block.type.spec.code || !block.textContent.includes('http')) return false;
      // Code, pictures and links with words of their own are spaces here, so the places stay right.
      let text = '';
      block.forEach((n) => void (text += n.isText && !marks.code.isInSet(n.marks) && (!linkOf(n) || isBare(n)) ? n.text! : ' '.repeat(n.nodeSize)));
      for (const m of text.matchAll(/(?<![^\s(])https?:\/\/[^\s<>"'()`]+/g)) {
        const [first] = readInline(m[0]);
        if (first?.kind !== 'link' || !first.bare) continue;
        const at = pos + 1 + m.index;
        const link = marks.link.create({ href: first.href });
        let was = false;
        let right = true;
        state.doc.nodesBetween(at, at + first.href.length, (n) => {
          if (!n.isText) return;
          was ||= !!linkOf(n);
          right &&= link.isInSet(n.marks);
        });
        if (right || (!was && empty && cursor > at && cursor <= at + m[0].length)) continue;
        tr.removeMark(at, at + m[0].length, marks.link).addMark(at, at + first.href.length, link);
      }
      return false;
    });
    return tr.docChanged ? tr : null;
  },
});
