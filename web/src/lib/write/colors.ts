// Colors the code on the page by its language. The colors aren't in the text.

import type { Node } from 'prosemirror-model';
import { Plugin, PluginKey, type Transaction } from 'prosemirror-state';
import { Decoration, DecorationSet, type EditorView } from 'prosemirror-view';
import { colorsOf, loadColors } from '../color-code';
import { nodes } from './schema';

/** Code up to this long is colored with each letter. Longer code is once he stops for a moment. */
const SHORT = 10_000;
const PAUSE = 200;

interface Block {
  pos: number;
  node: Node;
  /** Whether its colors are those of its text now. */
  done: boolean;
}

interface Colors {
  set: DecorationSet;
  blocks: Block[];
}

const key = new PluginKey<Colors>('colors');

/** Colors the blocks that aren't yet. `all` has the long ones too. */
function color(doc: Node, set: DecorationSet, was: Map<number, Block>, all: boolean): Colors {
  const blocks: Block[] = [];
  doc.descendants((node, pos) => {
    if (node.type !== nodes.code_block) return !node.isTextblock;
    const before = was.get(pos);
    let done = !!before?.done && before.node === node;
    const colors = done || (!all && node.content.size > SHORT) ? null : colorsOf(node.attrs.info as string, node.textContent);
    if (colors) {
      done = true;
      const at = pos + 1;
      set = set.remove(set.find(at, at + node.content.size)).add(
        doc,
        colors.map((c) => Decoration.inline(at + c.from, at + c.to, { class: `code-${c.kind}` })),
      );
    }
    blocks.push({ pos, node, done });
    return false;
  });
  return { set, blocks };
}

export const colors = new Plugin<Colors>({
  key,
  state: {
    init: (_, { doc }) => color(doc, DecorationSet.empty, new Map(), false),
    apply(tr: Transaction, now) {
      const all = !!tr.getMeta(key);
      if (!tr.docChanged && !all) return now;
      const was = new Map<number, Block>();
      let set = now.set.map(tr.mapping, tr.doc);
      for (const b of now.blocks) {
        const to = tr.mapping.mapResult(b.pos);
        if (!to.deletedAfter && tr.doc.nodeAt(to.pos)?.type === nodes.code_block) was.set(to.pos, b);
        // What's left of it is text now.
        else set = set.remove(set.find(tr.mapping.map(b.pos + 1, -1), tr.mapping.map(b.pos + 1 + b.node.content.size)));
      }
      return color(tr.doc, set, was, all);
    },
  },
  props: { decorations: (state) => key.getState(state)!.set },
  view(page) {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let isGone = false;
    const rest = (view: EditorView) => {
      clearTimeout(timer);
      if (key.getState(view.state)!.blocks.every((b) => b.done)) return;
      timer = setTimeout(() => {
        // Without what colors it, code stays plain.
        void loadColors().then(
          () => isGone || view.dispatch(view.state.tr.setMeta(key, true)),
          () => {},
        );
      }, PAUSE);
    };
    rest(page);
    return {
      update: (view, before) => key.getState(before) !== key.getState(view.state) && rest(view),
      destroy: () => {
        isGone = true;
        clearTimeout(timer);
      },
    };
  },
});
