// The menus for a topic and for a space, the same wherever one shows: on the
// Spaces page, on its own page and on the page that sorts topics. And what
// dragging a topic onto a space does, on the Spaces page and in the sidebar.

import { type ListMove, type MenuItem } from 'mica';
import { removeTopic, restoreTopic, setTopicStatus } from './actions';
import { closedStatus } from './archive';
import { OPEN_STATUSES, closeTopic, reopenSpace, reopenTopic, topicClosed } from './closing';
import { STATE_NAMES, setSpaceState } from './spaces';
import type { Screen } from './screen.svelte';
import { moveTopic } from './topics';
import { isNote, type Space, type Topic, type Task } from './types';
import { PROJECT_STATUS_NAMES } from './view';

/** A topic's id in a drag: the same one can show under several spaces. */
export const topicDragId = (space: string, topic: string) => `${space}|${topic}`;

/**
 * A topic dropped on another space moves there from the one it was dragged
 * from, with Undo; in its own, it takes that place among `shown`.
 */
export function dropTopic(screen: Screen, { id, from = '', to = '', index }: ListMove, shown?: readonly Topic[]): void {
  const r = screen.session.replica;
  const topic = r.topics.get(id.slice(id.indexOf('|') + 1));
  const space = r.spaces.get(to);
  if (!topic || !space) return;
  const undo = moveTopic(r, topic.id, from, to, shown, index);
  if (from !== to) screen.ui.say(`Moved ${topic.name} to ${space.name}`, undo);
}

/** Closes a topic, leaving its page if it shows, with Undo. */
export function putTopicAway(screen: Screen, p: Topic): void {
  const { ui, session } = screen;
  const undo = closeTopic(session.replica, p);
  if (ui.topic === p.id) ui.showSpaces();
  ui.say(`Closed ${p.name}`, undo);
}

/** Reopens a topic, naming the space that had to open with it, with Undo. */
export function bringTopicBack(screen: Screen, p: Topic): void {
  const { space, undo } = reopenTopic(screen.session.replica, p);
  screen.ui.say(`Reopened ${p.name}${space ? ` and ${space.name}` : ''}`, undo);
}

/** Reopens a space, with Undo. */
export function bringSpaceBack(screen: Screen, i: Space): void {
  screen.ui.say(`Reopened ${i.name}`, reopenSpace(screen.session.replica, i));
}

/** A topic's open tasks in sight, which closing it takes along. */
export function openTasksOf(screen: Screen, p: Topic): Task[] {
  return screen.liveTasks.filter((t) => t.topic_id === p.id && !isNote(t) && !closedStatus(t.status));
}

/** Closes at once, or asks first while open tasks would go with it. */
function askClose(screen: Screen, p: Topic): void {
  if (openTasksOf(screen, p).length) screen.ui.ask = { kind: 'close-topic', id: p.id };
  else putTopicAway(screen, p);
}

/** The states an open topic can be in, the one it's in ticked. */
export function topicStates(screen: Screen, p: Topic): MenuItem[] {
  return OPEN_STATUSES.map((s) => ({
    label: PROJECT_STATUS_NAMES[s],
    checked: p.status === s,
    radio: true,
    onselect: () => setTopicStatus(screen.session.replica, p, s),
  }));
}

/** `own` is the menu on the topic's own page, whose header has its state, its spaces and Reopen already. */
export function topicMenu(screen: Screen, p: Topic, own = false): MenuItem[] {
  const { ui, session } = screen;
  const r = session.replica;
  const closed = topicClosed(p, r);
  const end: MenuItem[] = !closed
    ? [{ label: 'Close', onselect: () => askClose(screen, p) }]
    : own
      ? []
      : [{ label: 'Reopen', onselect: () => bringTopicBack(screen, p) }];
  return [
    { label: 'Edit', onselect: () => (ui.ask = { kind: 'edit-topic', id: p.id }) },
    ...(own ? [] : [{ label: 'Choose spaces', onselect: () => (ui.ask = { kind: 'topic-spaces', id: p.id }) }]),
    { label: 'Make it a space', onselect: () => (ui.ask = { kind: 'make-space', id: p.id }) },
    ...(own || closed ? [] : [{ heading: 'Status' }, ...topicStates(screen, p)]),
    { separator: true },
    ...end,
    {
      label: 'Delete',
      danger: true,
      onselect: () => {
        removeTopic(r, p);
        if (ui.topic === p.id) ui.showSpaces();
        ui.say(`Deleted ${p.name}`, () => restoreTopic(r, p));
      },
    },
  ];
}

/** The states an open space can be in, the one it's in ticked. */
export function spaceStates(screen: Screen, i: Space): MenuItem[] {
  const r = screen.session.replica;
  return (['active', 'someday'] as const).map((s) => ({
    label: STATE_NAMES[s],
    checked: i.state === s,
    radio: true,
    onselect: () => setSpaceState(r, i, s),
  }));
}

/** `own` is the menu on the space's own page, whose header has its state and Reopen already. */
export function spaceMenu(screen: Screen, i: Space, own = false): MenuItem[] {
  const { ui, session } = screen;
  const r = session.replica;
  if (i.state === 'archived') {
    return [
      ...(own ? [] : [{ label: 'Reopen', onselect: () => bringSpaceBack(screen, i) }]),
      { label: 'Delete', danger: true, onselect: () => (ui.ask = { kind: 'delete-space', id: i.id }) },
    ];
  }
  return [
    { label: 'New topic here', onselect: () => (ui.ask = { kind: 'new-topic', space: i.id }) },
    ...(own
      ? []
      : [
          i.state === 'active'
            ? { label: 'Move to Someday', onselect: () => setSpaceState(r, i, 'someday') }
            : { label: 'Start now', onselect: () => setSpaceState(r, i, 'active') },
        ]),
    {
      label: 'Edit',
      onselect: () => {
        if (ui.page !== 'space' || ui.space !== i.id) ui.showSpace(i.id);
        ui.editingSpace = true;
      },
    },
    { separator: true },
    { label: 'Close', onselect: () => (ui.ask = { kind: 'close-space', id: i.id }) },
    { label: 'Delete', danger: true, onselect: () => (ui.ask = { kind: 'delete-space', id: i.id }) },
  ];
}
