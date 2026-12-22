// The menus for a topic and for an area, the same wherever one shows: on the
// Areas page, on its own page and on the page that sorts topics. And what
// dragging a topic onto an area does, on the Areas page and in the sidebar.

import { formatDuration, type ListMove, type MenuItem } from 'mica';
import { removeProject, restoreProject, setProjectStatus } from './actions';
import { closedStatus } from './archive';
import { OPEN_STATUSES, closeTopic, reopenArea, reopenTopic, topicClosed } from './closing';
import { STATE_NAMES, budgetTotal, setInterestState } from './interests';
import type { Screen } from './screen.svelte';
import { moveTopic } from './topics';
import { isNote, type Interest, type Project, type Task } from './types';
import { PROJECT_STATUS_NAMES } from './view';
import { overIfActive } from './week';

/** A topic's id in a drag: the same one can show under several areas. */
export const topicDragId = (area: string, topic: string) => `${area}|${topic}`;

/**
 * A topic dropped on another area moves there from the one it was dragged
 * from, with Undo; in its own, it takes that place among `shown`.
 */
export function dropTopic(screen: Screen, { id, from = '', to = '', index }: ListMove, shown?: readonly Project[]): void {
  const r = screen.session.replica;
  const topic = r.projects.get(id.slice(id.indexOf('|') + 1));
  const area = r.interests.get(to);
  if (!topic || !area) return;
  const undo = moveTopic(r, topic.id, from, to, shown, index);
  if (from !== to) screen.ui.say(`Moved ${topic.name} to ${area.name}`, undo);
}

/** Closes a topic, leaving its page if it shows, with Undo. */
export function putTopicAway(screen: Screen, p: Project): void {
  const { ui, session } = screen;
  const undo = closeTopic(session.replica, p);
  if (ui.project === p.id) ui.showInterests();
  ui.say(`Closed ${p.name}`, undo);
}

/** Reopens a topic, naming the area that had to open with it, with Undo. */
export function bringTopicBack(screen: Screen, p: Project): void {
  const { area, undo } = reopenTopic(screen.session.replica, p);
  screen.ui.say(`Reopened ${p.name}${area ? ` and ${area.name}` : ''}`, undo);
}

/** Reopens an area, with Undo. */
export function bringAreaBack(screen: Screen, i: Interest): void {
  screen.ui.say(`Reopened ${i.name}`, reopenArea(screen.session.replica, i));
}

/** A topic's open tasks in sight, which closing it takes along. */
export function openTasksOf(screen: Screen, p: Project): Task[] {
  return screen.spaceTasks.filter((t) => t.project_id === p.id && !isNote(t) && !closedStatus(t.status));
}

/** Closes at once, or asks first while open tasks would go with it. */
function askClose(screen: Screen, p: Project): void {
  if (openTasksOf(screen, p).length) screen.ui.ask = { kind: 'close-topic', id: p.id };
  else putTopicAway(screen, p);
}

/** The states an open topic can be in, the one it's in ticked. */
export function topicStates(screen: Screen, p: Project): MenuItem[] {
  return OPEN_STATUSES.map((s) => ({
    label: PROJECT_STATUS_NAMES[s],
    checked: p.status === s,
    radio: true,
    onselect: () => setProjectStatus(screen.session.replica, p, s),
  }));
}

/** `own` is the menu on the topic's own page, whose header has its state, its areas and Reopen already. */
export function topicMenu(screen: Screen, p: Project, own = false): MenuItem[] {
  const { ui, session } = screen;
  const r = session.replica;
  const closed = topicClosed(p, r);
  const end: MenuItem[] = !closed
    ? [{ label: 'Close', onselect: () => askClose(screen, p) }]
    : own
      ? []
      : [{ label: 'Reopen', onselect: () => bringTopicBack(screen, p) }];
  return [
    { label: 'Rename', onselect: () => (ui.ask = { kind: 'edit-topic', id: p.id }) },
    ...(own ? [] : [{ label: 'Choose areas', onselect: () => (ui.ask = { kind: 'topic-areas', id: p.id }) }]),
    { label: 'Make it an area', onselect: () => (ui.ask = { kind: 'make-area', id: p.id }) },
    ...(own || closed ? [] : [{ heading: 'Status' }, ...topicStates(screen, p)]),
    { separator: true },
    ...end,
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
 * What starting an area does to the weeks, muted at the end of Start now and Reopen: how
 * far past his hours it puts them, else the hours it adds. Only a hint.
 */
function startHint(screen: Screen, i: Interest): string | undefined {
  const over = overIfActive(screen.session.replica, i, screen.day, screen.now.getTime()).reduce((n, o) => n + o.over, 0);
  if (over) return `${formatDuration(over)} over`;
  const adds = budgetTotal(i);
  return adds ? `+${formatDuration(adds)} a week` : undefined;
}

/** The states an open area can be in, the one it's in ticked. */
export function areaStates(screen: Screen, i: Interest): MenuItem[] {
  const r = screen.session.replica;
  return (['active', 'someday'] as const).map((s) => ({
    label: STATE_NAMES[s],
    hint: s === 'active' && i.state !== 'active' ? startHint(screen, i) : undefined,
    checked: i.state === s,
    radio: true,
    onselect: () => setInterestState(r, i, s),
  }));
}

/** `own` is the menu on the area's own page, whose header has its state and Reopen already. */
export function areaMenu(screen: Screen, i: Interest, own = false): MenuItem[] {
  const { ui, session } = screen;
  const r = session.replica;
  if (i.state === 'archived') {
    return [
      ...(own ? [] : [{ label: 'Reopen', hint: startHint(screen, i), onselect: () => bringAreaBack(screen, i) }]),
      { label: 'Delete', danger: true, onselect: () => (ui.ask = { kind: 'delete-area', id: i.id }) },
    ];
  }
  return [
    { label: 'New topic here', onselect: () => (ui.ask = { kind: 'new-topic', area: i.id }) },
    ...(own
      ? []
      : [
          i.state === 'active'
            ? { label: 'Move to Someday', onselect: () => setInterestState(r, i, 'someday') }
            : { label: 'Start now', hint: startHint(screen, i), onselect: () => setInterestState(r, i, 'active') },
        ]),
    {
      label: 'Edit',
      onselect: () => {
        if (ui.page !== 'interest' || ui.interest !== i.id) ui.showInterest(i.id);
        ui.editingInterest = true;
      },
    },
    { separator: true },
    { label: 'Close', onselect: () => (ui.ask = { kind: 'close-area', id: i.id }) },
    { label: 'Delete', danger: true, onselect: () => (ui.ask = { kind: 'delete-area', id: i.id }) },
  ];
}
