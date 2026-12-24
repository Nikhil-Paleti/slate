// @vitest-environment happy-dom
import { tests } from 'commonmark-spec';
import { history } from 'prosemirror-history';
import type { Node } from 'prosemirror-model';
import { EditorState, TextSelection } from 'prosemirror-state';
import { EditorView } from 'prosemirror-view';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { typing } from './keys';
import { autoLinks } from './links';
import { sourceMarks } from './sources';
import { evenTables } from './tables';
import { readDoc, writeDoc } from './text';

let view: EditorView;
const leave = vi.fn();
const openLink = vi.fn();
afterEach(() => view.destroy());

/** A page with this text, the cursor where | is or at the end. */
function page(text = '') {
  view = new EditorView(document.createElement('div'), {
    state: EditorState.create({ doc: readDoc(text.replace('¦', '')), plugins: [sourceMarks, autoLinks, evenTables, ...typing({ leave, openLink }), history()] }),
  });
  let at = -1;
  const before = text.split('¦')[0]!;
  if (text.includes('¦')) {
    const words = before.split('\n').at(-1)!.replace(/^[\s>]*(?:[-*+]|\d+\.|#+)?\s*(?:\[.\]\s)?/, '').split('|').at(-1)!.trimStart();
    const after = text.split('¦')[1]!.split(/[\n|]/)[0]!.trimEnd();
    view.state.doc.descendants((n: Node, pos: number) => void (at < 0 && n.isTextblock && n.textContent === words + after && (at = pos + 1 + words.length)));
  }
  view.dispatch(view.state.tr.setSelection(at < 0 ? TextSelection.atEnd(view.state.doc) : TextSelection.create(view.state.doc, at)));
}

function press(key: string, mods: Partial<KeyboardEvent> = {}) {
  const e = new KeyboardEvent('keydown', { key, ...mods } as KeyboardEventInit);
  return !!view.someProp('handleKeyDown', (f) => f(view, e) || undefined);
}

/** Types it a letter at a time; \n is Enter and \b Backspace. */
function type(text: string) {
  for (const c of text) {
    if (c === '\n') press('Enter');
    else if (c === '\b') {
      if (!press('Backspace')) view.dispatch(view.state.tr.delete(view.state.selection.from - 1, view.state.selection.from));
    } else if (!press(c)) {
      const { from, to } = view.state.selection;
      const put = () => view.state.tr.insertText(c, from, to);
      if (!view.someProp('handleTextInput', (f) => f(view, from, to, c, put) || undefined)) view.dispatch(put());
    }
  }
}

const says = () => writeDoc(view.state.doc);

describe('typing on the page', () => {
  it('turns marks into what they stand for', () => {
    for (const [typed, text] of [
      ['# Goal\nText', '# Goal\n\nText'],
      ['### Small', '### Small'],
      ['a **bold** and *slanted* and ~~gone~~ b', 'a **bold** and *slanted* and ~~gone~~ b'],
      ['__bold__ _slanted_ snake_case_name', '**bold** *slanted* snake_case_name'],
      ['use `a_b` now', 'use `a_b` now'],
      ['2 * 3 * 4', '2 * 3 * 4'],
      ['see [docs](https://a.b/c) now', 'see [docs](https://a.b/c) now'],
      ['> said', '> said'],
      ['one\n---two', 'one\n\n---\n\ntwo'],
      ['```rust\nlet x;\n\n\nafter', '```rust\nlet x;\n```\n\nafter'],
      ['a **b', 'a **b'],
    ]) {
      page();
      type(typed!);
      expect(says(), typed).toBe(text);
    }
  });

  /** Typed, these look right a little too early to know better, or aren't done until Enter. */
  const EARLY: Record<string, number[]> = {
    'waits for Enter or more': [20, 96, 209, 254, 353],
    'has a mark in a tag or an address': [306, 307, 317, 346, 474, 475, 476, 479, 480, 599, 627, 628],
    'has two backticks among single ones': [330, 340, 349],
    'has marks no one would type': [392, 398, 410, 411, 414, 416, 441, 443, 444, 453, 455, 456, 468, 469],
  };

  it('says the same as the text does when it is opened', () => {
    const early = new Set(Object.values(EARLY).flat());
    const off: string[] = [];
    for (const t of tests) {
      const md = t.markdown.replace(/→/g, '\t').replace(/\n$/, '');
      if (/[\n\t]|^\s|\s$|\s{2}/.test(md) || !md || early.has(t.number)) continue;
      page();
      type(md);
      const [is, want] = [says(), writeDoc(readDoc(md))];
      if (is !== want) off.push(`${t.number} ${JSON.stringify(md)}: ${JSON.stringify(is)} for ${JSON.stringify(want)}`);
      view.destroy();
    }
    expect(off).toEqual([]);
  });

  it('writes what takes more than a line', () => {
    for (const [typed, text] of [
      ['~~~ py\nx\n\n\nafter', '```py\nx\n```\n\nafter'],
      ['~~~\nx', '```\nx\n```'],
      ['***\nx\n___\ny', '---\n\nx\n\n---\n\ny'],
      ['Goal **now**\n===\nText', '# Goal **now**\n\nText'],
      ['See\n[1]: notes.com "Notes"\nand [this][1] and [1].', 'See\n\n[1]: notes.com "Notes"\n\nand [this](https://notes.com "Notes") and [1](https://notes.com "Notes").'],
      ['\\- no list\n\\# \\*no\\* mark &copy; &#35; x', '\\- no list\n\n\\# \\*no\\* mark © # x'],
      ['`__init__` and `**kw`, it is _private_name', '`__init__` and `**kw`, it is _private_name'],
      ['***both*** *a **b** c* [*x* `y`](a.co)', '***both*** *a **b** c* [*x* `y`](https://a.co)'],
    ]) {
      page();
      type(typed!);
      expect(says(), typed).toBe(text);
    }
  });

  it('makes a callout, and a quote again with Backspace', () => {
    page();
    type('> [!tip]\nRead it');
    expect(says()).toBe('> [!TIP]\n> Read it');
    page('> [!TIP]\n> ¦Read it');
    type('\b');
    expect(says()).toBe('> Read it');
  });

  it('makes a footnote, and leaves it from an empty line', () => {
    page();
    type('So[^1] it is.\n[^1]: Because *x*\n\nAfter');
    expect(says()).toBe('So[^1] it is.\n\n[^1]: Because *x*\n\nAfter');
    const marked: string[] = [];
    view.state.doc.descendants((n) => void (n.marks.some((m) => m.type.name === 'note') && marked.push(n.text!)));
    expect(marked).toEqual(['[^1]']);
  });

  it('takes math as it is, and dollars as dollars', () => {
    for (const [typed, text, math] of [
      ['So $a_1*b_2*c$ and *x* ', 'So $a_1*b_2*c$ and *x*', ['$a_1*b_2*c$']],
      ['Set $\\{x\\}$ or $\\alpha_i b_i$.', 'Set $\\{x\\}$ or $\\alpha_i b_i$.', ['$\\{x\\}$', '$\\alpha_i b_i$']],
      ['It is $5 for *one* and $10', 'It is $5 for *one* and $10', []],
      ['\\$x$ y', '\\$x\\$ y', []],
      ['$$\na\nb\n\n\nafter', '$$\na\nb\n$$\n\nafter', []],
      ['$$x^2$$\nafter', '$$x^2$$\n\nafter', []],
      ['$x$\b y', '$x y', []],
    ] as const) {
      page();
      type(typed);
      expect(says(), typed).toBe(text);
      const marked: string[] = [];
      view.state.doc.descendants((n) => void (n.marks.some((m) => m.type.name === 'math') && marked.push(n.text!)));
      expect(marked, typed).toEqual(math);
    }
  });

  it('gives the marks back when Backspace comes right after', () => {
    page();
    type('- \b');
    expect(view.state.doc.textContent).toBe('- ');
    page();
    type('**b**\b');
    expect(view.state.doc.textContent).toBe('**b**');
  });

  it('writes lists: Enter goes on, and on an empty item it leaves; Tab goes in and Shift-Tab out', () => {
    page();
    type('- one\ntwo\n');
    press('Tab');
    type('deep\n');
    press('Tab', { shiftKey: true });
    type('three\n\nafter');
    expect(says()).toBe('- one\n- two\n  - deep\n- three\n\nafter');
    page();
    type('3. c\nd');
    expect(says()).toBe('3. c\n4. d');
    // The first item has nowhere to go, and Tab still stays in the text.
    page('- one');
    expect(press('Tab')).toBe(true);
    expect(press('Tab', { shiftKey: true })).toBe(true);
    expect(says()).toBe('- one');
    page('one');
    expect(press('Tab')).toBe(false);
  });

  it('writes task lists', () => {
    page();
    type('- [ ] call\npay\n\nafter');
    expect(says()).toBe('- [ ] call\n- [ ] pay\n\nafter');
    page();
    type('[] on its own');
    expect(says()).toBe('- [ ] on its own');
    page('- [x] done¦');
    type('\nnext');
    expect(says()).toBe('- [x] done\n- [ ] next');
  });

  it('takes off a heading, a box and a bullet with Backspace', () => {
    page('# ¦Goal');
    type('\b');
    expect(says()).toBe('Goal');
    page('- [ ] ¦call');
    type('\b');
    expect(says()).toBe('- call');
    type('\b');
    expect(says()).toBe('call');
  });

  it('breaks a line with Shift-Enter, and undoes', () => {
    page('one');
    press('Enter', { shiftKey: true });
    type('two');
    expect(says()).toBe('one\ntwo');
    press('z', { ctrlKey: true });
    expect(says()).toBe('one');
  });

  it('marks what is chosen with the usual keys', () => {
    page('one');
    view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, 1, 4)));
    press('b', { ctrlKey: true });
    press('i', { ctrlKey: true });
    expect(says()).toBe('***one***');
  });

  it('leaves on Ctrl-Enter, and opens a link on Alt-Enter', () => {
    page('see [docs](https://a.b/c)');
    press('Enter', { ctrlKey: true });
    expect(leave).toHaveBeenCalledTimes(1);
    press('Enter', { altKey: true });
    expect(openLink).toHaveBeenCalledWith('https://a.b/c');
  });
});

describe('addresses', () => {
  const links = () => {
    const out: string[] = [];
    view.state.doc.descendants((n) => void n.marks.forEach((m) => m.attrs.href && out.push(`${n.text}>${m.attrs.href as string}`)));
    return out;
  };

  it('become links once he is past them', () => {
    page();
    type('see https://a.b/c_d');
    expect(links()).toEqual([]);
    type('. ok');
    expect(links()).toEqual(['https://a.b/c_d>https://a.b/c_d']);
    page();
    type('https://a.b\nnext');
    expect(links()).toEqual(['https://a.b>https://a.b']);
    page();
    type('`https://a.b` x');
    expect(links()).toEqual([]);
  });

  it('need no https://', () => {
    page();
    type('Skills for github.com/Nikhil-Paleti/agent-skills, browsable at [skills](skills.nikhilpaleti.com) ');
    expect(links()).toEqual(['github.com/Nikhil-Paleti/agent-skills>https://github.com/Nikhil-Paleti/agent-skills', 'skills>https://skills.nikhilpaleti.com']);
    expect(says()).toBe('Skills for github.com/Nikhil-Paleti/agent-skills, browsable at [skills](https://skills.nikhilpaleti.com)');
    page();
    type('open main.rs and [it](main.rs) in src/lib.rs, e.g. now ');
    expect(links()).toEqual([]);
    page('notes.com¦ x');
    type('/a');
    expect(links()).toEqual(['notes.com/a>https://notes.com/a']);
    page('notes.com¦ x');
    type('\b\b\b');
    expect(links()).toEqual([]);
  });

  it('go where they say after he changes one', () => {
    page('https://a.b/c¦ x');
    type('\bzz');
    expect(links()).toEqual(['https://a.b/zz>https://a.b/zz']);
    expect(says()).toBe('https://a.b/zz x');
    page('[docs](https://a.b/c)¦');
    type(' or https://a.b/c x');
    expect(says()).toBe('[docs](https://a.b/c) or https://a.b/c x');
  });
});

describe('tables', () => {
  const T = '| Wood | Cost |\n| --- | --- |\n| Oak | 40 |';

  it('start from a line of heads', () => {
    page();
    type('| Wood | Cost |\nOak');
    press('Tab');
    type('40');
    expect(says()).toBe(T);
  });

  it('take a table written out in Markdown', () => {
    page();
    type('| **Wood** | Cost | |\n| :-- | --: | --- |\n| Oak | 40 | a \\| b |\n| Pine || x |\n\b\bafter');
    expect(says()).toBe('| **Wood** | Cost |  |\n| :-- | --: | --- |\n| Oak | 40 | a \\| b |\n| Pine |  | xafter |');
    page();
    type('Wood | Cost\n--- | :-:\nOak');
    expect(says()).toBe('| Wood | Cost |\n| --- | :-: |\n| Oak |  |');
  });

  it('go from cell to cell, and on to a new row', () => {
    page('| Wood | Cost |\n| --- | --- |\n| Oak | ¦40 |');
    press('Tab');
    type('Pine\n');
    expect(says()).toBe(`${T}\n| Pine |  |\n|  |  |`);
    type('\b');
    expect(says()).toBe(`${T}\n| Pine |  |`);
  });

  it('take a column at the end of a head, and give it back', () => {
    page('| Wood | Cost¦ |\n| --- | --- |\n| Oak | 40 |');
    type('|');
    expect(says()).toBe('| Wood | Cost |  |\n| --- | --- | --- |\n| Oak | 40 |  |');
    type('\b');
    expect(says()).toBe(T);
  });

  it('stay whole when cells are cut', () => {
    page(T);
    const cut = view.state.doc.firstChild!.child(1).nodeSize;
    view.dispatch(view.state.tr.delete(view.state.doc.firstChild!.child(0).nodeSize + 2, view.state.doc.firstChild!.child(0).nodeSize + 2 + 5));
    expect(cut).toBeGreaterThan(0);
    const rows = view.state.doc.firstChild!.content.content;
    expect(new Set(rows.map((r) => r.childCount)).size).toBe(1);
  });
});
