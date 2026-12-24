// Pages for tests, made up from every kind of block with text full of marks.

import type { Node } from 'prosemirror-model';
import { marks, nodes, schema } from '../write/schema';

/** Numbers that look random but are the same on every run. */
function dice(seed: number) {
  let s = seed;
  return (n: number) => {
    s = (Math.imul(s ^ (s >>> 15), 0x2c1b3c6d) + 0x9e3779b9) | 0;
    return ((s ^ (s >>> 13)) >>> 0) % n;
  };
}

const PIECES = ['word', 'a', ' ', ' ', '*', '**', '_', '`', '~~', '\\', '[', ']', '(', ')', '!', '#', '1.', '-', '+', '>', '|', ':', '.', 'snake_case', 'https://a.b/c_d', 'a.com/x', 'main.rs', '[x]', '---', '```', '~~~', '[!NOTE]', '===', '<b>', '<', '&amp;', '&', 'me@a.co', '"', '$', '$x_1$', '[^1]', '[^1]:', 'é', '🙂', '2 * 3'];

/** The same page for the same seed. */
export function madeUp(seed: number): Node {
  const d = dice(seed);
  const text = (): Node[] =>
    Array.from({ length: 1 + d(4) }, () => {
      const words = Array.from({ length: 1 + d(5) }, () => PIECES[d(PIECES.length)]!).join('');
      let on: Node['marks'] = [];
      for (const m of ['strong', 'em', 'strike', 'code'] as const) if (!d(5)) on = marks[m].create().addToSet(on);
      if (!d(6)) on = marks.link.create({ href: d(2) ? 'https://a.b/c_d' : 'https://a.b/x(y)*z*', title: d(3) ? '' : 'It is "so"' }).addToSet(on);
      if (!d(12)) return schema.text(['$x_1*y*$', '$$a\\_b$$', '$`c*`$'][d(3)]!, marks.math.create().addToSet(on.filter((m) => m.type !== marks.code)));
      return !d(9) ? nodes.picture.create({ file: 'f1', alt: 'A `gate` [x]' }, null, on.filter((m) => m.type !== marks.code)) : schema.text(words, on);
    });
  const para = () => nodes.paragraph.create(null, d(4) ? text() : [...text(), nodes.hard_break.create(), ...text()]);
  const list = (deep: number): Node => {
    const item = () => nodes.list_item.create({ done: [null, null, true, false][d(4)] }, [d(8) ? para() : d(2) || deep > 2 ? nodes.paragraph.create() : block(deep + 1), ...(deep < 3 && !d(3) ? [block(deep + 1)] : [])]);
    const items = Array.from({ length: 1 + d(3) }, item);
    return d(2) ? nodes.bullet_list.create({ mark: '-*+'[d(3)] }, items) : nodes.ordered_list.create({ start: 1 + d(12), mark: '.' }, items);
  };
  const block = (deep: number): Node => {
    switch (d(deep > 2 ? 4 : 10)) {
      case 9:
        return nodes.footnote.create({ label: ['1', 'a-b'][d(2)] }, [para(), ...(d(2) ? [block(deep + 1)] : [])]);
      case 0:
        return nodes.heading.create({ level: 1 + d(6) }, text());
      case 1:
        return nodes.code_block.create({ info: ['', 'rust', 'math'][d(3)], dollars: [null, 'line', 'lines'][d(3)] }, schema.text(['x = 1\n\n  y', '```\nin\n```', '# no'][d(3)]!));
      case 2:
        return nodes.horizontal_rule.create();
      case 4:
      case 5:
        return list(deep);
      case 6:
        return nodes.blockquote.create({ callout: d(3) ? null : ['note', 'tip', 'caution'][d(3)] }, [block(deep + 1), block(deep + 1)]);
      case 7: {
        const cols = 1 + d(3);
        const row = (head: boolean) => nodes.table_row.create(null, Array.from({ length: cols }, (_, c) => nodes.table_cell.create({ head, align: [null, 'right'][c % 2] }, d(5) ? text() : null)));
        return nodes.table.create(null, [row(true), row(false), row(false)]);
      }
      default:
        return para();
    }
  };
  const doc = nodes.doc.create(null, Array.from({ length: 1 + d(5) }, () => block(0)));
  doc.check();
  return doc;
}
