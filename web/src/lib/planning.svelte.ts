// Changing a status from the screen. An open task has an estimate and a day,
// so a note given an open status, or a task with no plan moved to Todo or In
// progress, asks for both first (components/PlanBox.svelte). Anything else
// changes at once. The API asks the same with needs_plan.

import { makeNote, moveCard, setStatus } from './actions';
import { reopenHome } from './closing';
import { quoted } from './names';
import { needsPlan, startOn } from './plan';
import type { Screen } from './screen.svelte';
import { isNote, type Task, type TaskStatus } from './types';
import type { Column } from './view';

export interface Asked {
  /** The task's id. */
  id: string;
  status: TaskStatus;
  /** Makes the change once it has a plan. */
  apply: () => void;
}

class Planning {
  /** What waits for an estimate and a day; PlanBox asks for them. */
  asked = $state.raw<Asked | null>(null);
}
export const planning = new Planning();

/** Whether giving `task` this status takes an estimate and a day it doesn't have. */
export function asksForPlan(task: Task, status: TaskStatus | null): boolean {
  return (isNote(task) || status !== 'backlog') && status !== task.status && needsPlan({ ...task, status });
}

/**
 * Gives a task this status, or null to make it a note. `apply` makes the
 * change where it's more than that, like a card dropped at a place in a
 * column. Asks for a plan first when it takes one, and does nothing if he
 * cancels. False when it didn't change there and then: it asks, or it can't.
 */
export function changeStatus(
  screen: Screen,
  task: Task,
  status: TaskStatus | null,
  apply: () => void = () => setStatus(screen.session.replica, screen.session.replica.tasks.get(task.id)!, status),
): boolean {
  if (status === task.status) {
    apply();
    return true;
  }
  const replica = screen.session.replica;
  if (status === null) {
    let why: string | null = null;
    const undo = replica.withUndo(() => {
      why = makeNote(replica, task);
      if (!why) apply();
    });
    if (why) screen.ui.say(why);
    else screen.ui.say(`${quoted(task)} is a note now`, undo);
    return why === null;
  }
  if (asksForPlan(task, status)) {
    planning.asked = { id: task.id, status, apply };
    return false;
  }
  if (isNote(task)) makeTask(screen, task, apply);
  else apply();
  return true;
}

/** Asks for the estimate and the day an open task doesn't have, and leaves its status alone. */
export function askPlan(task: Task): void {
  if (task.status) planning.asked = { id: task.id, status: task.status, apply: () => {} };
}

/** Drops a card into a board's column or a list's group at `index`, among its other cards: its status changes as above. */
export function dropCard(screen: Screen, col: Column, task: Task, index: number): void {
  const replica = screen.session.replica;
  // By priority, a note becomes a task to do.
  const status = col.note ? null : (col.status ?? (isNote(task) && col.priority !== undefined ? 'todo' : task.status));
  changeStatus(screen, task, status, () => void moveCard(replica, col, replica.tasks.get(task.id)!, index));
}

/** Does what was asked, now that there's an estimate and a day. */
export function answer(screen: Screen, { id, apply }: Asked, estimate: number, day: string): void {
  const task = screen.session.replica.tasks.get(id);
  if (!task) return;
  const plan = () => screen.session.replica.edit('task', id, { estimate, ...startOn(task, day) });
  if (isNote(task)) {
    makeTask(screen, task, () => {
      plan();
      apply();
    });
  } else {
    plan();
    apply();
  }
}

/** Makes a note a task and says so. Like a new task, it reopens a closed topic or space. */
function makeTask(screen: Screen, note: Task, change: () => void): void {
  const replica = screen.session.replica;
  let names: string[] = [];
  const undo = replica.withUndo(() => {
    change();
    ({ names } = reopenHome(replica, replica.tasks.get(note.id)!));
  });
  screen.ui.say(`${quoted(note)} is a task now${names.length ? `, and ${names.join(' and ')} reopened` : ''}`, undo);
}
