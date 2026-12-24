// What typing does on the page: Markdown's own marks turn into what they
// stand for as they're typed, and Enter, Tab and Backspace do what they do
// in a document.

import { baseKeymap, chainCommands, exitCode, setBlockType, toggleMark } from 'prosemirror-commands';
import { redo, undo } from 'prosemirror-history';
import { InputRule, inputRules, textblockTypeInputRule, undoInputRule, wrappingInputRule } from 'prosemirror-inputrules';
import { keymap } from 'prosemirror-keymap';
import type { Node, ResolvedPos } from 'prosemirror-model';
import { liftListItem, sinkListItem, splitListItem } from 'prosemirror-schema-list';
import { TextSelection, type Command, type EditorState, type Plugin, type Transaction } from 'prosemirror-state';
import { CALLOUT, MATH_BLOCK, RULE, definition } from '../markdown';
import { drawnKeys } from './drawn';
import { inlineRule, secondThoughts } from './marks';
import { marks, nodes } from './schema';
import { tableFromLine, tableKeys } from './tables';

/** The nearest thing of this kind around a place: how deep it is, or 0. */
function around($at: ResolvedPos, type: Node['type']): number {
  for (let d = $at.depth; d > 0; d--) if ($at.node(d).type === type) return d;
  return 0;
}

/** A rule for the start of a line, unless what it goes by was typed with a \ before it. */
function atStart(rule: InputRule): InputRule {
  const { handler } = rule as unknown as { handler: (state: EditorState, m: RegExpMatchArray, from: number, to: number) => Transaction | null };
  return new InputRule((rule as unknown as { match: RegExp }).match, (state, m, from, to) => (state.doc.rangeHasMark(from, to, marks.literal) ? null : handler(state, m, from, to)));
}

const rules = inputRules({
  rules: [
    textblockTypeInputRule(/^(#{1,6})\s$/, nodes.heading, (m) => ({ level: m[1]!.length })),
    textblockTypeInputRule(/^(?:```|~~~)([^\s`]+)\s$/, nodes.code_block, (m) => ({ info: m[1]! })),
    wrappingInputRule(/^\s*([-+*])\s$/, nodes.bullet_list, (m) => ({ mark: m[1]! })),
    wrappingInputRule(
      /^(\d{1,9})([.)])\s$/,
      nodes.ordered_list,
      (m) => ({ start: Number(m[1]), mark: m[2]! }),
      (m, before) => before.childCount + (before.attrs.start as number) === Number(m[1]),
    ),
    wrappingInputRule(/^\s*>\s$/, nodes.blockquote),
    wrappingInputRule(/^\[\^([^\]\s]+)\]:\s$/, nodes.footnote, (m) => ({ label: m[1]! }), () => false),
    // A box, in a list or on its own.
    new InputRule(/^\[([ xX]?)\]\s$/, (state, m, start, end) => {
      const done = /x/i.test(m[1]!);
      const tr = state.tr.delete(start, end);
      const $at = tr.doc.resolve(start);
      const item = around($at, nodes.list_item);
      if (item && $at.depth === item + 1 && $at.index(item) === 0) return tr.setNodeAttribute($at.before(item), 'done', done);
      const range = $at.parent.type === nodes.paragraph ? $at.blockRange() : null;
      if (!range || !range.parent.canReplaceWith(range.startIndex, range.endIndex, nodes.bullet_list)) return null;
      return tr.wrap(range, [{ type: nodes.bullet_list }, { type: nodes.list_item, attrs: { done } }]);
    }),
    new InputRule(/^---$/, (state, _, start) => {
      const $at = state.doc.resolve(start);
      // Under a line with bars in it, it may be a table's.
      if ($at.node(-1).maybeChild($at.index(-1) - 1)?.textContent.includes('|')) return null;
      if ($at.parent.type !== nodes.paragraph || !$at.node(-1).canReplaceWith($at.index(-1), $at.indexAfter(-1), nodes.horizontal_rule)) return null;
      const tr = state.tr.replaceWith($at.before(), $at.after(), [nodes.horizontal_rule.create(), nodes.paragraph.create()]);
      return tr.setSelection(TextSelection.create(tr.doc, $at.before() + 2));
    }),
    // The space after a | in a table that's typed out.
    new InputRule(/^\s$/, (state, _, start) => (state.doc.resolve(start).parent.type === nodes.table_cell ? state.tr : null)),
  ].map(atStart).concat(secondThoughts, inlineRule),
});

/** Enter: goes on with the list or leaves it, leaves code from an empty last line, and starts code or a table a line spells out. */
const enter: Command = (state, dispatch, view) => {
  const { $from, empty } = state.selection;
  const { parent } = $from;
  const atEnd = empty && $from.parentOffset === parent.content.size;
  if (parent.type === nodes.code_block) {
    if (!atEnd || !/(^|\n)\n$/.test(parent.textContent)) return false;
    if (dispatch) {
      const tr = state.tr.delete($from.pos - /\n{1,2}$/.exec(parent.textContent)![0].length, $from.pos);
      const after = tr.selection.$from.after();
      tr.insert(after, nodes.paragraph.create());
      dispatch(tr.setSelection(TextSelection.create(tr.doc, after + 1)).scrollIntoView());
    }
    return true;
  }
  if (atEnd && parent.type === nodes.paragraph) {
    const text = parent.textContent;
    const isLiteral = state.doc.rangeHasMark($from.start(), $from.end(), marks.literal);
    const fence = isLiteral ? null : /^(?:`{3,}([^`]*)|~{3,}(.*))$/.exec(text);
    if (fence && $from.node(-1).canReplaceWith($from.index(-1), $from.indexAfter(-1), nodes.code_block)) {
      dispatch?.(state.tr.delete($from.start(), $from.end()).setBlockType($from.start(), $from.start(), nodes.code_block, { info: (fence[1] ?? fence[2]!).trim() }));
      return true;
    }
    if (!isLiteral && RULE.test(text) && $from.node(-1).canReplaceWith($from.index(-1), $from.indexAfter(-1), nodes.horizontal_rule)) {
      const tr = state.tr.replaceWith($from.before(), $from.after(), [nodes.horizontal_rule.create(), nodes.paragraph.create()]);
      dispatch?.(tr.setSelection(TextSelection.create(tr.doc, $from.before() + 2)).scrollIntoView());
      return true;
    }
    // [!NOTE] at the start of a quote makes it a callout.
    const callout = CALLOUT.exec(text);
    if (!isLiteral && callout && $from.node(-1).type === nodes.blockquote && !$from.index(-1)) {
      const tr = state.tr.setNodeAttribute($from.before(-1), 'callout', callout[1]!.toLowerCase());
      dispatch?.(tr.delete($from.start(), $from.end()).scrollIntoView());
      return true;
    }
    // $$ starts math, and $$x^2$$ is all of it.
    const math = parent.childCount === 1 ? MATH_BLOCK.exec(text) : null;
    if (!isLiteral && math && !math[2] && $from.node(-1).canReplaceWith($from.index(-1), $from.indexAfter(-1), nodes.code_block)) {
      const tex = math[1]?.trim();
      const block = nodes.code_block.create({ info: 'math', dollars: tex ? 'line' : 'lines' }, tex ? state.schema.text(tex) : null);
      const tr = state.tr.replaceWith($from.before(), $from.after(), tex ? [block, nodes.paragraph.create()] : block);
      dispatch?.(tr.setSelection(TextSelection.near(tr.doc.resolve($from.before() + (tex ? block.nodeSize : 0) + 1))).scrollIntoView());
      return true;
    }
    // === under a line makes that the title.
    const above = $from.node(-1).maybeChild($from.index(-1) - 1);
    if (!isLiteral && /^=+$/.test(text) && above?.type === nodes.paragraph && above.childCount) {
      const at = $from.before() - above.nodeSize;
      const words = above.content.content.map((n) => (n.type === nodes.hard_break ? state.schema.text(' ') : n));
      const tr = state.tr.replaceWith(at, $from.after(), [nodes.heading.create({ level: 1 }, words), nodes.paragraph.create()]);
      dispatch?.(tr.setSelection(TextSelection.near(tr.doc.resolve(at + above.nodeSize + 1))).scrollIntoView());
      return true;
    }
    if (!isLiteral && definition(text)?.end === text.length) {
      const tr = state.tr.replaceWith($from.before(), $from.after(), [nodes.definition.create(null, state.schema.text(text)), nodes.paragraph.create()]);
      dispatch?.(tr.setSelection(TextSelection.near(tr.doc.resolve($from.after() + 1))).scrollIntoView());
      return true;
    }
    if (tableFromLine(state, dispatch)) return true;
  }
  const item = around($from, nodes.list_item);
  if (!item || $from.depth !== item + 1) return false;
  const done = $from.node(item).attrs.done as boolean | null;
  return splitListItem(nodes.list_item, done === null ? undefined : { done: false })(state, dispatch, view);
};

/** Backspace at the start of a line first takes away what the line is. */
const backspace: Command = (state, dispatch, view) => {
  const { $from, empty } = state.selection;
  if (!empty || $from.parentOffset > 0) return false;
  const { parent } = $from;
  // A callout is a quote again first.
  const box = $from.depth > 1 && !$from.index(-1) ? $from.node(-1) : null;
  if (box?.type === nodes.blockquote && box.attrs.callout) {
    dispatch?.(state.tr.setNodeAttribute($from.before(-1), 'callout', null));
    return true;
  }
  if (parent.type === nodes.heading || (parent.type === nodes.code_block && !parent.childCount)) return setBlockType(nodes.paragraph)(state, dispatch);
  const item = around($from, nodes.list_item);
  if (!item || $from.depth !== item + 1 || $from.index(item) > 0) return false;
  if ($from.node(item).attrs.done !== null) {
    dispatch?.(state.tr.setNodeAttribute($from.before(item), 'done', null));
    return true;
  }
  return liftListItem(nodes.list_item)(state, dispatch, view);
};

/** Tab moves a list item in or out. In a list it never leaves the text, even where there's nowhere to go. */
const tab =
  (by: 1 | -1): Command =>
  (state, dispatch, view) => {
    const { $from } = state.selection;
    if ($from.parent.type === nodes.code_block && by === 1) {
      dispatch?.(state.tr.insertText('  '));
      return true;
    }
    const item = around($from, nodes.list_item);
    if (!item) return false;
    if (by === 1) sinkListItem(nodes.list_item)(state, dispatch, view);
    else if ($from.depth > 2 && $from.node(item - 2).type === nodes.list_item) liftListItem(nodes.list_item)(state, dispatch, view);
    return true;
  };

/** From the text of a callout to its kind, open to pick another. */
const toKind: Command = (state, dispatch, view) => {
  const { $from } = state.selection;
  for (let d = $from.depth; d > 0; d--) {
    if (!$from.node(d).attrs.callout) continue;
    if (!dispatch) return true;
    const kind = (view?.nodeDOM($from.before(d)) as HTMLElement | null)?.querySelector<HTMLElement>(':scope > .callout-title button');
    kind?.focus();
    kind?.click();
    return true;
  }
  return false;
};

const lineBreak: Command = (state, dispatch) => {
  const { $from } = state.selection;
  if ($from.parent.type.spec.code) dispatch?.(state.tr.insertText('\n').scrollIntoView());
  else if ($from.parent.type === nodes.paragraph) dispatch?.(state.tr.replaceSelectionWith(nodes.hard_break.create()).scrollIntoView());
  return true;
};

/** Down from the last line of code that ends the page starts a line under it. */
const pastCode: Command = (state, dispatch) => {
  const { $from, empty } = state.selection;
  if (!empty || $from.parent.type !== nodes.code_block || $from.after() < state.doc.content.size) return false;
  if ($from.parent.textContent.slice($from.parentOffset).includes('\n')) return false;
  return exitCode(state, dispatch);
};

/** The address of the link the cursor is in. */
export function linkAt(state: EditorState): string | null {
  const { $from } = state.selection;
  const on = [...$from.marks(), ...($from.nodeAfter?.marks ?? []), ...($from.nodeBefore?.marks ?? [])].find((m) => m.type === marks.link);
  return (on?.attrs.href as string | undefined) ?? null;
}

/** All of the keys. `leave` is ⌘↵, and `openLink` ⌥↵ in a link, as in Google Docs. */
export function typing({ leave, openLink }: { leave: () => void; openLink: (href: string) => void }): Plugin[] {
  return [
    rules,
    keymap(drawnKeys),
    keymap(tableKeys),
    keymap({
      Enter: enter,
      Backspace: chainCommands(undoInputRule, backspace),
      Tab: tab(1),
      'Shift-Tab': chainCommands(tab(-1), toKind),
      'Shift-Enter': lineBreak,
      ArrowDown: pastCode,
      'Mod-Enter': (state, dispatch) => {
        if (state.selection.$from.parent.type === nodes.code_block) return exitCode(state, dispatch);
        leave();
        return true;
      },
      'Alt-Enter': (state) => {
        const href = linkAt(state);
        if (href) openLink(href);
        return !!href;
      },
      'Mod-b': toggleMark(marks.strong),
      'Mod-i': toggleMark(marks.em),
      'Mod-e': toggleMark(marks.code),
      'Mod-Shift-x': toggleMark(marks.strike),
      'Mod-z': undo,
      'Shift-Mod-z': redo,
      'Mod-y': redo,
    }),
    keymap(baseKeymap),
  ];
}
