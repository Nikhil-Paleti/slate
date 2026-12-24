// Keeps the mark for math on what is math: $x^2$ gets it once it's whole,
// and loses it once it isn't. The dollars stay in the text.

import type { Node } from 'prosemirror-model';
import { Plugin } from 'prosemirror-state';
import { readInline, type Inline } from '../markdown';
import { sourceOf } from './marks';
import { marks, nodes } from './schema';

const isMath = (n: Node): boolean => !!marks.math.isInSet(n.marks);

/** Where the math is in a text. */
function mathIn(src: string): { from: number; to: number }[] {
  const out: { from: number; to: number }[] = [];
  const see = (x: Inline): void => void (x.kind === 'math' ? out.push(x.at) : 'inside' in x && x.inside.forEach(see));
  readInline(src).forEach(see);
  return out;
}

export const mathMarks = new Plugin({
  appendTransaction(trs, old, state) {
    if (!trs.some((t) => t.docChanged)) return null;
    const start = old.doc.content.findDiffStart(state.doc.content);
    if (start === null) return null;
    const end = Math.max(start, old.doc.content.findDiffEnd(state.doc.content)!.b);
    const tr = state.tr;
    state.doc.nodesBetween(Math.max(0, start - 1), Math.min(state.doc.content.size, end + 1), (block, pos) => {
      if (!block.isTextblock) return true;
      if (block.type.spec.code || block.type === nodes.definition || !(block.textContent.includes('$') || block.content.content.some(isMath))) return false;
      const at = pos + 1;
      const found = mathIn(sourceOf(block, block.content.size));
      block.forEach((n, offset) => {
        // One in a link is as it was read.
        if (!isMath(n) || n.marks.some((m) => m.type === marks.link)) return;
        if (!found.some((f) => f.from <= offset && offset + n.nodeSize <= f.to)) tr.removeMark(at + offset, at + offset + n.nodeSize, marks.math);
      });
      for (const f of found) {
        const [from, to] = [at + f.from, at + f.to];
        // Dollars he left as they were are only dollars.
        if (to < start || from > end || state.doc.rangeHasMark(from, to, marks.math)) {
          let all = true;
          state.doc.nodesBetween(from, to, (n) => void (n.isText && !isMath(n) && (all = false)));
          if (all || !state.doc.rangeHasMark(from, to, marks.math)) continue;
        }
        tr.addMark(from, to, marks.math.create());
      }
      return false;
    });
    return tr.docChanged ? tr : null;
  },
});
