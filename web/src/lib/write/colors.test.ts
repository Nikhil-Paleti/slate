// @vitest-environment happy-dom
import { EditorState, type Transaction } from 'prosemirror-state';
import { EditorView } from 'prosemirror-view';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { loadColors } from '../color-code';
import { colors } from './colors';
import { nodes } from './schema';
import { readDoc } from './text';

const start = (text: string) => EditorState.create({ doc: readDoc(text), plugins: [colors] });
const spans = (state: EditorState) => colors.getState(state)!.set.find().map((d) => state.doc.textBetween(d.from, d.to)).sort();
/** The same as if the page had just been opened with this text. */
const isRight = (state: EditorState) => {
  const at = (s: EditorState) => colors.getState(s)!.set.find().map((d) => [d.from, d.to]).sort(([a], [b]) => a! - b!);
  expect(at(state)).toEqual(at(EditorState.create({ doc: state.doc, plugins: [colors] })));
};
const step = (state: EditorState, make: (tr: Transaction) => Transaction) => state.apply(make(state.tr));

it('come to the page once what colors code is here', async () => {
  const view = new EditorView(document.createElement('div'), { state: start('```py\nreturn\n```') });
  expect(spans(view.state)).toEqual([]);
  await vi.waitFor(() => expect(view.dom.querySelector('.code-keyword')?.textContent).toBe('return'));
  view.destroy();
});

describe('the colors on the page', () => {
  beforeAll(loadColors);
  const TWO = 'Words\n\n```py\nreturn 1\n```\n\n```py\nimport os\n```';

  it('move along with what is written before them, and only one block is colored again', () => {
    const was = start(TWO);
    const state = step(was, (tr) => tr.insertText('More ', 1));
    expect(spans(state)).toEqual(['1', 'import', 'return']);
    expect(colors.getState(state)!.blocks.map((b) => b.done)).toEqual([true, true]);
    isRight(state);
    // Writing at the end of a word that has a color.
    isRight(step(state, (tr) => tr.insertText('s', 19)));
  });

  it('are right when blocks are taken out, moved, joined or turned into text', () => {
    const state = start(TWO);
    const first = state.doc.child(1);
    const at = state.doc.child(0).nodeSize;
    const without = step(state, (tr) => tr.delete(at, at + first.nodeSize));
    expect(spans(without)).toEqual(['import']);
    isRight(without);
    isRight(step(without, (tr) => tr.insert(at, first)));
    isRight(step(state, (tr) => tr.delete(at, at + first.nodeSize).insert(tr.doc.content.size, first)));
    isRight(step(state, (tr) => tr.join(at + first.nodeSize)));
    const text = step(state, (tr) => tr.setBlockType(at + 1, at + 1, nodes.paragraph));
    expect(spans(text)).toEqual(['import']);
    // From the middle of the first block's word into the text before it.
    const mixed = step(state, (tr) => tr.delete(3, at + 4));
    expect(mixed.doc.child(0).textContent).toBe('Wourn 1');
    expect(spans(mixed)).toEqual(['import']);
    isRight(step(state, (tr) => tr.setNodeAttribute(at, 'info', 'cpp')));
  });
});
