// Moving a task to another project from the keyboard: the choices the
// picker lists, and the move itself with a note on what it changed.

import { projectArchived } from './archive';
import { setProject } from './actions';
import type { Replica } from './replica.svelte';
import type { Project, Task } from './types';
import { visible } from './view';

export interface Choice {
  /** A project's id, or null for none. */
  value: string | null;
  label: string;
}

const open = (p: Project) => p.status !== 'done' && p.status !== 'canceled';

/** No project, then the open projects, and the task's own even when it's closed. */
export function projectChoices(r: Replica, task: Task): Choice[] {
  return [
    { value: null, label: 'No topic' },
    ...visible(r.projects.values())
      .filter((p) => (open(p) && !projectArchived(p, r)) || p.id === task.project_id)
      .map((p) => ({ value: p.id, label: p.name })),
  ];
}

/** Moves the task. Returns a line that says where it went, or null when nothing changed. */
export function moveTask(r: Replica, task: Task, to: string | null): string | null {
  if (task.project_id === to) return null;
  setProject(r, task, to);
  return to ? `Moved to ${r.projects.get(to)?.name ?? 'its topic'}.` : 'Took it out of its topic.';
}
