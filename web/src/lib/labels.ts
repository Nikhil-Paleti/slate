// Labels: made by naming one that isn't there yet.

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
