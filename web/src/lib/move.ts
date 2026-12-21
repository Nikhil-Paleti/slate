// Moving a task to another space or project from the keyboard: the
// choices each picker lists, and the move itself with a note on what it
// changed. A move to another space gives the task the next id there; its
// old id still finds it.

import { projectArchived } from './archive';
import { moveToSpace, setProject } from './actions';
import type { Replica } from './replica.svelte';
import type { Project, Space, Task } from './types';
import { sortedSpaces, visible } from './view';

/** Where a task can go: a space, and a project in it or none. */
export interface Place {
  space: string;
  project: string | null;
}

export interface Choice {
  value: Place;
  label: string;
}

const open = (p: Project) => p.status !== 'done' && p.status !== 'canceled';

/** Every space but the task's own. */
export function spaceChoices(r: Replica, task: Task): Choice[] {
  return sortedSpaces(r.spaces.values())
    .filter((s) => s.id !== task.space_id)
    .map((s) => ({ value: { space: s.id, project: null }, label: s.name }));
}

/**
 * No project, then the open projects in the task's space, then those in
 * each other space, named with their space. Picking one of those moves the
 * task there too.
 */
export function projectChoices(r: Replica, task: Task): Choice[] {
  const here = task.space_id;
  if (!here) return [];
  const spaces = sortedSpaces(r.spaces.values());
  const out: Choice[] = [{ value: { space: here, project: null }, label: 'No project' }];
  const of = (s: Space) =>
    visible(r.projects.values(), s.id).filter(
      (p) => (open(p) && !projectArchived(p, r)) || p.id === task.project_id,
    );
  const home = spaces.find((s) => s.id === here);
  if (home) for (const p of of(home)) out.push({ value: { space: here, project: p.id }, label: p.name });
  for (const s of spaces) {
    if (s.id === here) continue;
    for (const p of of(s)) out.push({ value: { space: s.id, project: p.id }, label: `${p.name} · ${s.name}` });
  }
  return out;
}

/** The choice that matches where the task is now, for the picker to start on. */
export function currentChoice(choices: Choice[], task: Task): Place | undefined {
  return choices.find((c) => c.value.space === task.space_id && c.value.project === task.project_id)?.value;
}

/**
 * Moves the task, and its subtasks if it changes space. Returns a line to
 * show: where it went, and the labels that came off because they belong
 * to the old space. Null when nothing changed.
 */
export function moveTask(r: Replica, task: Task, to: Place): string | null {
  const space = r.spaces.get(to.space);
  if (!space) return null;
  const project = to.project ? r.projects.get(to.project) : undefined;
  const changesSpace = task.space_id !== to.space;
  if (!changesSpace && task.project_id === to.project) return null;
  const dropped = changesSpace ? task.labels.filter((l) => r.labels.get(l)?.space_id === task.space_id).length : 0;
  if (changesSpace) moveToSpace(r, task, to.space);
  setProject(r, r.tasks.get(task.id) ?? task, to.project);
  const where = project ? (changesSpace ? `${project.name} in ${space.name}` : project.name) : space.name;
  const lead = !changesSpace && !project ? 'Took it out of its project' : `Moved to ${where}`;
  if (!dropped) return `${lead}.`;
  return `${lead}. ${dropped === 1 ? 'Its label' : `Its ${dropped} labels`} from the old space came off.`;
}
