// The menus for a topic and for an area, the same wherever one shows: on the
// Areas page, on its own page and on the page that sorts topics.

import { formatDuration, type MenuItem } from 'mica';
import { archiveProject, removeProject, restoreProject, setProjectStatus, unarchiveProject } from './actions';
import { closedStatus } from './archive';
import { budgetTotal, setInterestState } from './interests';
import type { Screen } from './screen.svelte';
import { PROJECT_STATUSES, isNote, type Interest, type Project } from './types';
import { PROJECT_STATUS_NAMES } from './view';
import { overIfActive } from './week';

/** Archives a topic, leaving its page if it shows, with Undo. */
export function archiveTopic(screen: Screen, p: Project): void {
  const { ui, session } = screen;
  archiveProject(session.replica, p);
  if (ui.project === p.id) ui.showInterests();
  ui.say(`Archived ${p.name}`, () => unarchiveProject(session.replica, p));
}

/** Archives at once, or asks first while open tasks would go with it. */
function askArchive(screen: Screen, p: Project): void {
  const open = screen.allSpaceTasks.some((t) => t.project_id === p.id && !isNote(t) && !closedStatus(t.status));
  if (open) screen.ui.ask = { kind: 'archive-topic', id: p.id };
  else archiveTopic(screen, p);
}

export function topicMenu(screen: Screen, p: Project): MenuItem[] {
  const { ui, session } = screen;
  const r = session.replica;
  return [
    { label: 'Rename', onselect: () => (ui.ask = { kind: 'edit-topic', id: p.id }) },
    { label: 'Choose areas', onselect: () => (ui.ask = { kind: 'topic-areas', id: p.id }) },
    { label: 'Make it an area', onselect: () => (ui.ask = { kind: 'make-area', id: p.id }) },
    { heading: 'Status' },
    ...PROJECT_STATUSES.map((s) => ({
      label: PROJECT_STATUS_NAMES[s],
      checked: p.status === s,
      radio: true,
      onselect: () => setProjectStatus(r, p, s),
    })),
    { separator: true },
    p.archived_at != null
      ? { label: 'Unarchive', onselect: () => unarchiveProject(r, p) }
      : { label: 'Archive', onselect: () => askArchive(screen, p) },
    {
      label: 'Delete',
      danger: true,
      onselect: () => {
        removeProject(r, p);
        if (ui.project === p.id) ui.showInterests();
        ui.say(`Deleted ${p.name}`, () => restoreProject(r, p));
      },
    },
  ];
}

/**
 * What starting an area does to the weeks, muted at the end of Start now: how
 * far past his hours it puts them, else the hours it adds. Only a hint.
 */
function startHint(screen: Screen, i: Interest): string | undefined {
  const over = overIfActive(screen.session.replica, i, screen.day, screen.now.getTime()).reduce((n, o) => n + o.over, 0);
  if (over) return `${formatDuration(over)} over`;
  const adds = budgetTotal(i);
  return adds ? `+${formatDuration(adds)} a week` : undefined;
}

export function areaMenu(screen: Screen, i: Interest): MenuItem[] {
  const { ui, session } = screen;
  const r = session.replica;
  if (i.state === 'archived') {
    return [
      { label: 'Bring back', onselect: () => setInterestState(r, i, 'active') },
      { label: 'Delete', danger: true, onselect: () => (ui.ask = { kind: 'delete-area', id: i.id }) },
    ];
  }
  return [
    { label: 'New topic here', onselect: () => (ui.ask = { kind: 'new-topic', area: i.id }) },
    i.state === 'active'
      ? { label: 'Move to Someday', onselect: () => setInterestState(r, i, 'someday') }
      : { label: 'Start now', hint: startHint(screen, i), onselect: () => setInterestState(r, i, 'active') },
    {
      label: 'Edit',
      onselect: () => {
        if (ui.page !== 'interest' || ui.interest !== i.id) ui.showInterest(i.id);
        ui.editingInterest = true;
      },
    },
    { separator: true },
    { label: 'Archive', onselect: () => (ui.ask = { kind: 'archive-area', id: i.id }) },
    { label: 'Delete', danger: true, onselect: () => (ui.ask = { kind: 'delete-area', id: i.id }) },
  ];
}
