// Checklists on issues: each item is its own row (a checkitem), so ticking
// one here and adding another on the phone both survive sync. Items keep the
// person's order in `position`, like cards on the board.

import { between, placeAt } from './order';
import type { Replica } from './replica.svelte';
import type { CheckItem } from './types';
import type { Progress } from './view';

function byPosition(a: CheckItem, b: CheckItem): number {
  return a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created || (a.id < b.id ? -1 : 1);
}

/** An issue's live items, in order. */
export function itemsOf(items: Iterable<CheckItem>, issueId: string): CheckItem[] {
  return [...items].filter((k) => !k.deleted && k.issue_id === issueId).sort(byPosition);
}

/** Done out of all, for every issue that has a checklist. */
export function checklistCounts(items: Iterable<CheckItem>): Map<string, Progress> {
  const out = new Map<string, Progress>();
  for (const k of items) {
    if (k.deleted || !k.issue_id) continue;
    const p = out.get(k.issue_id) ?? { done: 0, total: 0 };
    p.total++;
    if (k.done) p.done++;
    out.set(k.issue_id, p);
  }
  return out;
}

/** Adds an item to the end of an issue's checklist (`list` is it, in order). */
export function addItem(r: Replica, issueId: string, text: string, list: CheckItem[]): string | null {
  const t = text.trim();
  if (!t) return null;
  const last = list.at(-1)?.position ?? '';
  return r.create('checkitem', { issue_id: issueId, text: t, done: false, position: between(last, null) ?? '' });
}

export function toggleItem(r: Replica, k: CheckItem): void {
  r.edit('checkitem', k.id, { done: !k.done });
}

/** New text; an empty one leaves the item as it was. */
export function renameItem(r: Replica, k: CheckItem, text: string): void {
  const t = text.trim();
  if (t && t !== k.text) r.edit('checkitem', k.id, { text: t });
}

export function removeItem(r: Replica, k: CheckItem): void {
  r.edit('checkitem', k.id, { deleted: true });
}

export function restoreItem(r: Replica, k: CheckItem): void {
  r.edit('checkitem', k.id, { deleted: false });
}

/** Moves an item to `index` in the checklist (`list` is it, in order). */
export function moveItem(r: Replica, list: CheckItem[], id: string, index: number): void {
  for (const [kid, position] of placeAt(list, id, index)) r.edit('checkitem', kid, { position });
}
