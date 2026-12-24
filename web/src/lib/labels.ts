// Labels: made by naming one that isn’t there yet, renamed, and deleted.

import { labelColor } from './quickadd';
import type { Replica } from './replica.svelte';
import type { Label, Task } from './types';

/** The label with this name, however it's written: "errand" is "Errand". */
export function labelNamed(r: Replica, name: string): Label | undefined {
  const wanted = name.trim().toLowerCase();
  return [...r.labels.values()].find((l) => !l.deleted && l.name.toLowerCase() === wanted);
}

/** Puts the label with this name on a card, and makes it first if there's none. */
export function addLabelNamed(r: Replica, t: Task, name: string): void {
  if (!name.trim()) return;
  const id = labelNamed(r, name)?.id ?? r.create('label', { name: name.trim(), color: labelColor(name.trim()) });
  if (!t.labels.includes(id)) r.edit('task', t.id, { labels: [...t.labels, id] });
}

/** Gives a label another name, on every card it's on. Says why not, when it can't. */
export function renameLabel(r: Replica, l: Label, name: string): string | null {
  const to = name.trim();
  if (!to) return 'A label needs a name';
  const same = labelNamed(r, to);
  if (same && same.id !== l.id) return `There’s already a label called ${same.name}`;
  if (to !== l.name) r.edit('label', l.id, { name: to });
  return null;
}

/** Deletes labels, or brings them back. Cards keep the link, so one that's back is on all its cards again. */
export function setLabelsDeleted(r: Replica, labels: readonly Label[], deleted: boolean): void {
  for (const l of labels) if (l.deleted !== deleted) r.edit('label', l.id, { deleted });
}
