// Keeps the marks for math and for [^1] on what they're for: $x^2$ gets its
// mark once it's whole, and loses it once it isn't. The dollars and brackets
// stay in the text, and drawn.ts shows what they say.

import type { Mark, Node } from 'prosemirror-model';
import { Plugin } from 'prosemirror-state';
import { readInline, type Inline, type Targets } from '../markdown';
import { sourceOf } from './marks';
import { isSource, marks, nodes } from './schema';
import { targetsIn } from './text';

interface Found {
  from: number;
  to: number;
  mark: Mark;
}

/** Where the math and the footnotes are in a text. */
function sourcesIn(src: string, targets: Targets): Found[] {
  const out: Found[] = [];
  const see = (x: Inline): void => {
    if (x.kind === 'math' || x.kind === 'note') out.push({ ...x.at, mark: marks[x.kind].create() });
    else if ('inside' in x) x.inside.forEach(see);
  };
  readInline(src, targets).forEach(see);
  return out;
}

const notes = (targets: Targets): string => [...targets.keys()].filter((k) => k.startsWith('^')).sort().join('\n');

export const sourceMarks = new Plugin({
  appendTransaction(trs, old, state) {
    if (!trs.some((t) => t.docChanged)) return null;
    const start = old.doc.content.findDiffStart(state.doc.content);
    if (start === null) return null;
    const end = Math.max(start, old.doc.content.findDiffEnd(state.doc.content)!.b);
    const targets = targetsIn(state.doc);
    // A footnote that came or went is for the whole page.
    const all = notes(targets) !== notes(targetsIn(old.doc));
    const tr = state.tr;
    const { size } = state.doc.content;
    state.doc.nodesBetween(all ? 0 : Math.max(0, start - 1), all ? size : Math.min(size, end + 1), (block, pos) => {
      if (!block.isTextblock) return true;
      if (block.type.spec.code || block.type === nodes.definition || !(/\$|\[\^/.test(block.textContent) || block.content.content.some(isSource))) return false;
      const at = pos + 1;
      const found = sourcesIn(sourceOf(block, block.content.size), targets);
      block.forEach((n, offset) => {
        // One in a link is as it was read.
        const has = n.marks.find((m) => m.type === marks.math || m.type === marks.note);
        if (!has || n.marks.some((m) => m.type === marks.link)) return;
        if (!found.some((f) => f.mark.eq(has) && f.from <= offset && offset + n.nodeSize <= f.to)) tr.removeMark(at + offset, at + offset + n.nodeSize, has);
      });
      for (const f of found) {
        const [from, to] = [at + f.from, at + f.to];
        const had = state.doc.rangeHasMark(from, to, f.mark.type);
        // Dollars he left as they were are only dollars.
        const isNew = (to >= start && from <= end) || (all && f.mark.type === marks.note);
        let whole = true;
        state.doc.nodesBetween(from, to, (n) => void (n.isText && !f.mark.isInSet(n.marks) && (whole = false)));
        if (!whole && (had || isNew)) tr.addMark(from, to, f.mark);
      }
      return false;
    });
    return tr.docChanged ? tr : null;
  },
});
