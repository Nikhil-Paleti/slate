import { Fragment, Slice, type Node } from 'prosemirror-model';
import { describe, expect, it } from 'vitest';
import { marks, nodes, schema } from './schema';
import { keepText, readDoc, writeDoc } from './text';
import { madeUp } from '../test/made-up-page';

const round = (s: string) => writeDoc(readDoc(s));

describe('a page as Markdown', () => {
  it('writes each piece the way it is usually written', () => {
    for (const s of [
      '# Goal\n\nKeep it to **one page**, _not_ two: see `a_b` and snake_case, 2 * 3.'.replace('_not_', '*not*'),
      '- one\n- two\n  1. a\n  2. b\n- [ ] do\n- [x] done',
      '3. c\n4. d',
      '> said\n>\n> - so',
      '```rust\nlet x = 1;\n```',
      '| Wood | Cost |\n| --- | --: |\n| Oak \\| elm | **40** |',
      '![The gate](slate-file:f1) and [words](https://a.b/c) and https://a.b/c_d.',
      'one\ntwo\n\n---\n\nthree',
      '- a\n\n  Then\n- b',
      '- # Head\n- > said\n- ```\n  x\n  ```\n- - a\n  - b',
      'So[^1] it is[^b].\n\n[^1]: Because\n[^b]: One\n\n    - two\n\nEnd [^x]',
      '> [!NOTE]\n> Read this\n>\n> - a\n\n> [!TIP]\n>\n> - b',
      'So $x_1*y*z$ costs $5, not $10.\n\n$$\na\n- b\n$$\n\n$$c$$\n\n```math\nd\n```',
      'See [this](https://a.b/c "What it is") and ![that](https://a.b/p.png).\n\n[1]: https://a.b/c\n[2]: https://a.b/d',
    ])
      expect(round(s)).toBe(s);
  });

  it('keeps text that looks like a mark as text', () => {
    const says = (text: string) => writeDoc(nodes.doc.create(null, nodes.paragraph.create(null, schema.text(text))));
    expect(says('- not a list')).toBe('\\- not a list');
    expect(says('1. not a list')).toBe('1\\. not a list');
    expect(says('# not a heading')).toBe('\\# not a heading');
    expect(says('a *star* b')).toBe('a \\*star\\* b');
    expect(says('[ ] a [link](https://a.b)')).toContain('\\[link\\]');
    expect(says('C:\\dir')).toBe('C:\\dir');
  });

  it('drops empty lines and the spaces around text, which Markdown has no way to say', () => {
    const p = (t = '') => nodes.paragraph.create(null, t ? schema.text(t) : null);
    expect(writeDoc(nodes.doc.create(null, [p(), p(' a '), p(), p('b'), p()]))).toBe('a\n\nb');
    expect(writeDoc(readDoc(''))).toBe('');
    // A mark stops where the words do.
    const bold = schema.text('bold ', [marks.strong.create()]);
    expect(writeDoc(nodes.doc.create(null, nodes.paragraph.create(null, [schema.text('a '), bold, schema.text('b')])))).toBe('a **bold** b');
  });

  it('reads back what it wrote, whatever is on the page', () => {
    for (let seed = 1; seed <= Number(process.env.FUZZ ?? 1000); seed++) {
      const doc = madeUp(seed);
      const text = writeDoc(doc);
      // Where it had to be careful it may write it plainer the next time, and say the same.
      if (round(text) !== text) expect(readDoc(round(text)).toJSON(), `${seed}: ${JSON.stringify(text)}`).toEqual(readDoc(text).toJSON());
      // Not a letter lost: marks aside, and the $ around math, both say the same.
      const letters = (n: Node) => n.textBetween(0, n.content.size, '', ' ').replace(/[\s$]+/g, '');
      expect(letters(readDoc(text)), `${seed}: ${JSON.stringify(text)}`).toBe(letters(doc));
    }
  });
});

/** A note as someone might write it by hand: nothing in it is the way writeDoc would. */
const HIS = `Setup
=====
# Plan #
Some *old* and __strong__ text, \\$5.  
second line
* first
* second
    * deep one
    * deep two

1) uno
1) dos

- [ ] call  the shop
- [X] pay

|a|b|
|-|:-:|
|1|2|
|long cell|x|
> quoted
> more
\`\`\`js
let a = '\`';
\`\`\`
***
![Gate](slate-file:f1)
<https://a.b/c> and [ref][1]

    set in
    by four

~~~ py
tilde
~~~
+ loose

+ # Head
lazy

Under it
---
> goes
on

**Across
both** lines\\
&copy; me & [this][1], ![far](https://a.b/p.png "Far")
~struck~ <me@a.co>

[1]: <https://a.b/ref> 'Ref'


The end.
`;

describe('keeping what he did not touch', () => {
  /** The text after an edit on the page. */
  const edit = (text: string, change: (doc: Node) => Node) => {
    const doc = readDoc(text);
    return keepText(text, writeDoc(doc), writeDoc(change(doc)));
  };
  /** Puts `words` where `find` is in the page's text. */
  const swap = (find: string, words: string) => (doc: Node) => {
    let at = -1;
    doc.descendants((n, pos) => void (n.isText && at < 0 && n.text!.includes(find) && (at = pos + n.text!.indexOf(find))));
    const $at = doc.resolve(at);
    return doc.replace(at, at + find.length, new Slice(Fragment.from(words ? schema.text(words, $at.marksAcross($at) ?? []) : null), 0, 0));
  };
  const changed = (a: string, b: string) => {
    const [x, y] = [a.split('\n'), b.split('\n')];
    return { gone: x.filter((l) => !y.includes(l)), new: y.filter((l) => !x.includes(l)) };
  };

  it('gives the text back as it was when nothing changed', () => {
    for (const s of [HIS, HIS.replace(/\n/g, '\r\n'), '', '  \n', 'a\n\n\n\nb   ']) expect(edit(s, (d) => d)).toBe(s);
  });

  it('changes only the line he changed', () => {
    for (const [find, words, line, now] of [
      ['second line', '2nd line', 'second line', '2nd line'],
      ['deep two', 'deep 2', '    * deep two', '    * deep 2'],
      ['the shop', 'them', '- [ ] call  the shop', '- [ ] call  them'],
      ['long cell', 'cell', '|long cell|x|', '|cell|x|'],
      ['more', 'less', '> more', '> less'],
      ['let', 'const', "let a = '`';", "const a = '`';"],
      ['The end', 'Done', 'The end.', 'Done.'],
      ['uno', '1', '1) uno', '1) 1'],
      ['by four', 'by 4', '    by four', '    by 4'],
      ['tilde', 'wave', 'tilde', 'wave'],
      ['loose', 'tight', '+ loose', '+ tight'],
      ['Head', 'Top', '+ # Head', '+ # Top'],
      ['lazy', 'busy', 'lazy', 'busy'],
      ['Under', 'Over', 'Under it', 'Over it'],
      ['both', 'two', 'both** lines\\', 'two** lines\\'],
      [' me & ', ' you & ', '&copy; me & [this][1], ![far](https://a.b/p.png "Far")', '&copy; you & [this][1], ![far](https://a.b/p.png "Far")'],
      ['struck', 'out', '~struck~ <me@a.co>', '~out~ <me@a.co>'],
    ] as const) {
      const out = edit(HIS, swap(find, words));
      expect(changed(HIS, out), find).toEqual({ gone: [line], new: [now] });
      expect(out.split('\n').length, find).toBe(HIS.split('\n').length);
      // Windows line ends stay Windows line ends.
      expect(edit(HIS.replace(/\n/g, '\r\n'), swap(find, words))).toBe(out.replace(/\n/g, '\r\n'));
    }
  });

  it('leaves the rest alone when he adds or takes away a block', () => {
    const more = edit(HIS, (d) => d.copy(d.content.append(Fragment.from(nodes.paragraph.create(null, schema.text('New.'))))));
    expect(more.trimEnd()).toBe(`${HIS.trimEnd()}\n\nNew.`);
    const first = edit(HIS, (d) => d.copy(d.content.cut(d.firstChild!.nodeSize)));
    expect(HIS.endsWith(first.trimStart())).toBe(true);
    expect(first).toContain('__strong__');
  });

  it('always says what is on the page, whichever way the text was written', () => {
    for (let seed = 1; seed <= 300; seed++) {
      const [a, b] = [madeUp(seed), madeUp(seed + 5000)];
      // Written another way: other marks, and no lines between what doesn't need them.
      const text = writeDoc(a).replace(/\*\*/g, '__').replace(/^- /gm, '*   ').replace(/\n\n(#|>|```|\|)/g, '\n$1');
      const doc = readDoc(text);
      const now = doc.copy(doc.content.append(b.content));
      const out = keepText(text, writeDoc(doc), writeDoc(now));
      expect(writeDoc(readDoc(out)), String(seed)).toBe(writeDoc(now));
    }
  });
});
