// Edits the screens make to issues, each a few fields at once. They go
// through the replica, so they show at once and sync in the background.

import { between, placeAt } from './order';
import type { Replica } from './replica.svelte';
import type { Habit, Issue, IssueStatus, Priority, Project, ProjectStatus, Schedule } from './types';
import type { Column } from './view';

export function setStatus(r: Replica, i: Issue, status: IssueStatus): void {
  if (i.status !== status) r.edit('issue', i.id, { status });
}

export function setPriority(r: Replica, i: Issue, priority: Priority): void {
  if (i.priority !== priority) r.edit('issue', i.id, { priority });
}

export function setDue(r: Replica, i: Issue, due: string | null): void {
  if (i.due !== due) r.edit('issue', i.id, { due });
}

export function toggleLabel(r: Replica, i: Issue, labelId: string): void {
  const labels = i.labels.includes(labelId) ? i.labels.filter((l) => l !== labelId) : [...i.labels, labelId];
  r.edit('issue', i.id, { labels });
}

export function setProject(r: Replica, i: Issue, projectId: string | null): void {
  if (i.project_id !== projectId) r.edit('issue', i.id, { project_id: projectId });
}

export function rename(r: Replica, i: Issue, title: string): void {
  const t = title.trim();
  if (t && t !== i.title) r.edit('issue', i.id, { title: t });
}

export function describe(r: Replica, i: Issue, description: string): void {
  if (description !== i.description) r.edit('issue', i.id, { description });
}

/**
 * Moves an issue, and its sub-issues, to another space. The project and
 * labels belong to the old space, so they come off; the server gives each
 * a new number there.
 */
export function moveToSpace(r: Replica, i: Issue, spaceId: string): void {
  if (i.space_id === spaceId) return;
  const keep = (labels: string[]) => labels.filter((l) => r.labels.get(l)?.space_id !== i.space_id);
  const move = (x: Issue) =>
    r.edit('issue', x.id, {
      space_id: spaceId,
      project_id: null,
      labels: keep(x.labels),
    });
  move(i);
  for (const kid of r.issues.values()) {
    if (kid.parent_id === i.id && !kid.deleted) move(kid);
  }
}

/** A new sub-issue under `parent`, in its space and project. Only one level deep. */
export function addSubIssue(r: Replica, parent: Issue, title: string): string | null {
  const t = title.trim();
  if (!t || parent.parent_id || !parent.space_id) return null;
  return r.create('issue', {
    space_id: parent.space_id,
    project_id: parent.project_id,
    parent_id: parent.id,
    title: t,
    status: 'todo',
  });
}

export function remove(r: Replica, i: Issue): void {
  r.edit('issue', i.id, { deleted: true });
}

export function restore(r: Replica, i: Issue): void {
  r.edit('issue', i.id, { deleted: false });
}

/**
 * Drops a card into a board column at `index` (counted among the column's
 * other cards): sets the column's status or priority, and the order.
 */
export function moveCard(r: Replica, col: Column, i: Issue, index: number): void {
  const fields: Partial<Issue> = {};
  if (col.status !== undefined && i.status !== col.status) fields.status = col.status;
  if (col.priority !== undefined && i.priority !== col.priority) fields.priority = col.priority;
  for (const [id, position] of placeAt(col.issues, i.id, index)) {
    if (id === i.id) fields.position = position;
    else r.edit('issue', id, { position });
  }
  if (Object.keys(fields).length) r.edit('issue', i.id, fields);
}

/** A new project at the end of its space's list. */
export function createProject(r: Replica, spaceId: string, name: string, after: Project[]): string | null {
  const n = name.trim();
  if (!n) return null;
  const last = after.filter((p) => p.space_id === spaceId).at(-1)?.position ?? '';
  return r.create('project', { space_id: spaceId, name: n, status: 'active', position: between(last, null) ?? '' });
}

export function setProjectStatus(r: Replica, p: Project, status: ProjectStatus): void {
  if (p.status !== status) r.edit('project', p.id, { status });
}

/** Renames and re-describes a project; a blank name keeps the old one. */
export function editProject(r: Replica, p: Project, name: string, description: string): void {
  const fields: Partial<Project> = {};
  const n = name.trim();
  if (n && n !== p.name) fields.name = n;
  if (description !== p.description) fields.description = description;
  if (Object.keys(fields).length) r.edit('project', p.id, fields);
}

/** Deletes a project. Its issues keep their link, so restoring brings it all back. */
export function removeProject(r: Replica, p: Project): void {
  r.edit('project', p.id, { deleted: true });
}

export function restoreProject(r: Replica, p: Project): void {
  r.edit('project', p.id, { deleted: false });
}

/** A new habit at the end of its space's list, counting from `today`. */
export function createHabit(
  r: Replica,
  spaceId: string,
  name: string,
  schedule: Schedule,
  target: number,
  today: string,
  after: Habit[],
  look: { color: string; icon: string } = { color: '', icon: '' },
): string | null {
  const n = name.trim();
  if (!n) return null;
  const last = after
    .filter((h) => h.space_id === spaceId)
    .map((h) => h.position)
    .sort()
    .at(-1);
  return r.create('habit', {
    space_id: spaceId,
    name: n,
    schedule,
    target: Math.min(Math.max(Math.round(target) || 1, 1), 99),
    starts: today,
    position: between(last ?? '', null) ?? '',
    color: look.color,
    icon: look.icon,
  });
}

/** Changes a habit's fields, sending only the ones that differ. */
export function editHabit(r: Replica, h: Habit, fields: Partial<Habit>): void {
  const changed: Partial<Habit> = {};
  for (const [k, v] of Object.entries(fields) as [keyof Habit, unknown][]) {
    if (JSON.stringify(h[k]) !== JSON.stringify(v)) (changed as Record<string, unknown>)[k] = v;
  }
  if (Object.keys(changed).length) r.edit('habit', h.id, changed);
}
