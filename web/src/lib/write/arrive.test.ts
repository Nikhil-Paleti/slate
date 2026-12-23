import { EditorState, TextSelection } from 'prosemirror-state';
import { describe, expect, it } from 'vitest';
import { madeUp } from '../test/made-up-page';
import { show, Versions } from './arrive';
import { readDoc, writeDoc } from './text';

describe('an edit that arrives', () => {
  const NOW = 1_000_000_000;
  const busy = { unsaved: true, typed: NOW, now: NOW };
  const still = { unsaved: false, typed: 0, now: NOW };

  it('comes in beside what he typed, saved or not', () => {
    const v = new Versions('# Plan\n\nBuy wood');
    expect(v.settle('# Plan\n\nBuy wood and nails', '# Plan\n\nBuy wood\n\nAdded by an agent', busy)).toBe('# Plan\n\nBuy wood and nails\n\nAdded by an agent');
    // His was saved a moment ago, but the agent had read the text before that.
    v.add('# Plan\n\nBuy wood and nails', NOW - 5000);
    expect(v.settle('# Plan\n\nBuy wood and nails', '# My plan\n\nBuy wood', { ...still, typed: NOW - 5000 })).toBe('# My plan\n\nBuy wood and nails');
  });

  it('stays when both write in an empty text at once', () => {
    const v = new Versions('');
    v.add('Mine.', NOW - 500);
    expect(v.settle('Mine.', 'By an agent.', busy)).toBe('By an agent.\n\nMine.');
  });

  it('is taken as it is when he typed nothing, or it was made from his text', () => {
    const v = new Versions('one\n\ntwo');
    expect(v.settle('one\n\ntwo', 'three', still)).toBe('three');
    v.add('one\n\ntwo\n\nhis', NOW - 1000);
    expect(v.settle('one\n\ntwo\n\nhis', 'one\n\nhis', busy)).toBe('one\n\nhis');
  });

  it('puts an earlier text back when that is what comes, as Undo in History does', () => {
    const v = new Versions('one');
    v.add('one\n\nby an agent', NOW - 1000);
    expect(v.settle('one\n\nby an agent', 'one', still)).toBe('one');
  });

  it('does not bring back words that were taken out of a text from long ago', () => {
    const v = new Versions('a\nb');
    v.add('a\nb\nmine', NOW - 10 * 60 * 1000);
    expect(v.settle('a\nb\nmine', 'x\nb', still)).toBe('x\nb');
  });

  it('settles on the same text on two devices, and stops', () => {
    // Both changed the same word; the later save is the one both get.
    const other = new Versions('red');
    other.add('blue', NOW - 60_000);
    expect(other.settle('blue', 'green', still)).toBe('green');
    expect(other.settle('blue', 'green', { ...still, typed: NOW - 1000 })).toBe('blue');
  });
});

describe('showing it', () => {
  /** The page with the cursor at ¦, then changed; where the cursor went is marked the same way. */
  const after = (text: string, want: string) => {
    const doc = readDoc(text);
    let at = 1;
    doc.descendants((n, pos) => void (n.isText && n.text!.includes('¦') && (at = pos + n.text!.indexOf('¦'))));
    const clean = EditorState.create({ doc }).tr.delete(at, at + 1).doc;
    const state = EditorState.create({ doc: clean, selection: TextSelection.create(clean, at) });
    const next = state.apply(show(state, readDoc(want)));
    expect(writeDoc(next.doc)).toBe(want);
    return writeDoc(next.tr.insertText('¦').doc);
  };

  it('leaves the cursor in the words it was in', () => {
    expect(after('one\n\ntwo ¦here\n\nthree', 'ONE\n\ntwo here\n\nthree\n\nfour')).toBe('ONE\n\ntwo ¦here\n\nthree\n\nfour');
    expect(after('one\n\ntwo ¦here', 'new\n\nnew too\n\none\n\ntwo here')).toBe('new\n\nnew too\n\none\n\ntwo ¦here');
    expect(after('one two ¦here', 'ONE two here')).toBe('ONE two ¦here');
    expect(after('- a\n- b¦b\n- c', '- [x] a\n- bb\n- c\n- d')).toContain('b¦b');
    expect(after('gone\n\ntwo¦', 'two')).toBe('two¦');
  });

  it('makes any page of any other', () => {
    for (let seed = 1; seed <= 400; seed++) {
      const [a, b] = [madeUp(seed), readDoc(writeDoc(madeUp(seed + 9000)))];
      const { doc } = show(EditorState.create({ doc: a }), b);
      doc.check();
      expect(writeDoc(doc), String(seed)).toBe(writeDoc(b));
    }
  });

  it('goes to and from an empty page', () => {
    expect(after('¦', 'one\n\ntwo')).toContain('one');
    expect(after('one¦', '')).toBe('¦');
  });
});
