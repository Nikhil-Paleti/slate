// Tables on the page. Tab goes from cell to cell and past the last one to a
// new row; Enter goes down; | at the end of a head adds a column.
// Backspace in an empty row, or an empty column's head, takes it away.

import type { Node, ResolvedPos } from 'prosemirror-model';
import { Plugin, TextSelection, type Command, type EditorState, type Transaction } from 'prosemirror-state';
import { nodes } from './schema';

interface Cell {
  table: Node;
  /** Where the table starts. */
  at: number;
  row: number;
  col: number;
}

function cellAt($at: ResolvedPos): Cell | null {
  for (let d = $at.depth; d > 0; d--) if ($at.node(d).type === nodes.table) return { table: $at.node(d), at: $at.before(d), row: $at.index(d), col: $at.index(d + 1) };
  return null;
}

/** Where a cell of the table that starts at `at` starts. */
function startOf(table: Node, at: number, row: number, col: number): number {
  let pos = at + 1;
  for (let r = 0; r < row; r++) pos += table.child(r).nodeSize;
  pos += 1;
  for (let c = 0; c < col; c++) pos += table.child(row).child(c).nodeSize;
  return pos;
}

const emptyLike = (cell: Node, head: boolean) => nodes.table_cell.create({ head, align: cell.attrs.align as string | null });

function goTo(tr: Transaction, at: number, row: number, col: number): Transaction {
  const table = tr.doc.nodeAt(at)!;
  return tr.setSelection(TextSelection.create(tr.doc, startOf(table, at, row, col) + 1)).scrollIntoView();
}

/** The same, after what's in the cell. */
function toEnd(tr: Transaction, at: number, row: number, col: number): Transaction {
  const table = tr.doc.nodeAt(at)!;
  const start = startOf(table, at, row, col) + 1;
  return tr.setSelection(TextSelection.create(tr.doc, start + table.child(row).child(col).content.size)).scrollIntoView();
}

function addRow(tr: Transaction, { table, at }: Cell, row: number): Transaction {
  const like = table.child(0);
  const cells = Array.from({ length: like.childCount }, (_, c) => emptyLike(like.child(c), false));
  return tr.insert(row < table.childCount ? startOf(table, at, row, 0) - 1 : at + table.nodeSize - 1, nodes.table_row.create(null, cells));
}

const next =
  (by: 1 | -1): Command =>
  (state, dispatch) => {
    const cell = cellAt(state.selection.$from);
    if (!cell) return false;
    const { table, at } = cell;
    const cols = table.child(0).childCount;
    const n = cell.row * cols + cell.col + by;
    if (n < 0) return true;
    const row = Math.floor(n / cols);
    dispatch?.(goTo(row < table.childCount ? state.tr : addRow(state.tr, cell, row), at, row, n % cols));
    return true;
  };

const down: Command = (state, dispatch) => {
  const cell = cellAt(state.selection.$from);
  if (!cell) return false;
  const row = cell.row + 1;
  dispatch?.(goTo(row < cell.table.childCount ? state.tr : addRow(state.tr, cell, row), cell.at, row, cell.col));
  return true;
};

const addColumn: Command = (state, dispatch) => {
  const { $from, empty } = state.selection;
  const cell = cellAt($from);
  if (!cell || cell.row || !empty || !$from.parentOffset || $from.parentOffset < $from.parent.content.size) return false;
  if (dispatch) {
    const tr = state.tr;
    for (let r = cell.table.childCount - 1; r >= 0; r--) {
      const like = cell.table.child(r).child(cell.col);
      tr.insert(startOf(cell.table, cell.at, r, cell.col) + like.nodeSize, nodes.table_cell.create({ head: r === 0 }));
    }
    dispatch(goTo(tr, cell.at, 0, cell.col + 1));
  }
  return true;
};

const isEmpty = (cell: Node): boolean => !cell.childCount;

const takeAway: Command = (state, dispatch) => {
  const { $from, empty } = state.selection;
  const cell = cellAt($from);
  if (!cell || !empty || $from.parentOffset) return false;
  const { table, at, row, col } = cell;
  if (!isEmpty($from.parent)) return true;
  const rows = table.content.content;
  if (rows.every((r) => r.content.content.every(isEmpty))) {
    const tr = state.tr.replaceWith(at, at + table.nodeSize, nodes.paragraph.create());
    dispatch?.(tr.setSelection(TextSelection.create(tr.doc, at + 1)));
    return true;
  }
  if (row > 0 && rows[row]!.content.content.every(isEmpty)) {
    if (dispatch) {
      const start = startOf(table, at, row, 0) - 1;
      const tr = state.tr.delete(start, start + rows[row]!.nodeSize);
      dispatch(toEnd(tr, at, row - 1, rows[0]!.childCount - 1));
    }
    return true;
  }
  if (row === 0 && rows[0]!.childCount > 1 && rows.every((r) => isEmpty(r.child(col)))) {
    if (dispatch) {
      const tr = state.tr;
      for (let r = rows.length - 1; r >= 0; r--) {
        const start = startOf(table, at, r, col);
        tr.delete(start, start + rows[r]!.child(col).nodeSize);
      }
      dispatch(toEnd(tr, at, 0, Math.max(0, col - 1)));
    }
    return true;
  }
  return true;
};

export const tableKeys: Record<string, Command> = {
  Tab: next(1),
  'Shift-Tab': next(-1),
  Enter: down,
  'Shift-Enter': down,
  '|': addColumn,
  Backspace: takeAway,
};

/** A line like | Wood | Cost | becomes a table with those heads. */
export function tableFromLine(state: EditorState, dispatch?: (tr: Transaction) => void): boolean {
  const { $from } = state.selection;
  const m = /^\|(.+)\|\s*$/.exec($from.parent.textContent);
  if (!m || $from.parent.type !== nodes.paragraph || !$from.node(-1).canReplaceWith($from.index(-1), $from.indexAfter(-1), nodes.table)) return false;
  const heads = m[1]!.split('|').map((t) => t.trim());
  const row = (head: boolean) => nodes.table_row.create(null, heads.map((t) => nodes.table_cell.create({ head }, head && t ? state.schema.text(t) : null)));
  if (dispatch) {
    const at = $from.before();
    dispatch(goTo(state.tr.replaceWith(at, $from.after(), nodes.table.create(null, [row(true), row(false)])), at, 1, 0));
  }
  return true;
}

/** Keeps a table a table after a cut or a paste across cells: every row as wide, and the heads on top. */
export const evenTables = new Plugin({
  appendTransaction(trs, _, state) {
    if (!trs.some((t) => t.docChanged)) return null;
    const tr = state.tr;
    state.doc.descendants((table, pos) => {
      if (table.type !== nodes.table) return !table.isTextblock;
      const cols = Math.max(...table.content.content.map((r) => r.childCount));
      let bad = false;
      const rows = table.content.content.map((r, i) => {
        const cells = Array.from({ length: cols }, (_, c) => {
          const cell = r.maybeChild(c);
          const align = (table.child(0).maybeChild(c)?.attrs.align ?? null) as string | null;
          if (cell && cell.attrs.head === (i === 0) && cell.attrs.align === align) return cell;
          bad = true;
          return nodes.table_cell.create({ head: i === 0, align }, cell?.content);
        });
        return nodes.table_row.create(null, cells);
      });
      if (bad) tr.replaceWith(tr.mapping.map(pos), tr.mapping.map(pos + table.nodeSize), nodes.table.create(null, rows));
      return false;
    });
    return tr.docChanged ? tr : null;
  },
});
