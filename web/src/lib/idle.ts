// The nudge for a timer left running: after an hour with no presses or keys
// in the app here and no changes to slate from any device, the app asks
// whether the timer should end where the work did.

import { dismiss, toast } from 'mica';
import type { Replica } from './replica.svelte';
import { runningEntry, stopTimer } from './time';
import type { TimeEntry } from './types';

/** How long nothing happens before the nudge. */
export const IDLE_MS = 60 * 60_000;

const KEY = 'slate.active';

/** The last press or key on this device, kept across reloads. */
export class Activity {
  #last: number;

  constructor(private storage: Pick<Storage, 'getItem' | 'setItem'>) {
    this.#last = Number(storage.getItem(KEY)) || 0;
  }

  get last(): number {
    return this.#last;
  }

  /** Notes a press or key; saves at most twice a minute. */
  touch(now: number): void {
    if (now - this.#last < 30_000) return;
    this.#last = now;
    try {
      this.storage.setItem(KEY, String(now));
    } catch {
      // Private mode or a full disk: it still counts until a reload.
    }
  }
}

/** The newest change to tasks, checklists, time or habits, from any device. */
export function newestChange(r: Replica): number {
  let newest = 0;
  for (const table of [r.tasks, r.checkitems, r.timeentries, r.checkins]) {
    for (const row of table.values()) if (row.updated > newest) newest = row.updated;
  }
  return newest;
}

/**
 * When the running timer has gone `limit` with nothing happening: the moment
 * the last thing happened, which is where to stop it. Otherwise null.
 */
export function idleSince(entry: TimeEntry | null, lastActive: number, now: number, limit = IDLE_MS): number | null {
  if (!entry?.started_at || entry.ended_at !== null) return null;
  const since = Math.max(entry.started_at, lastActive);
  return now - since >= limit ? since : null;
}

const TOAST = 'idle';

/** Shows the nudge, once for each quiet stretch, and takes it away when the timer stops. */
export class IdleNudge {
  #shown: { entry: string; since: number } | null = null;

  constructor(
    private r: Replica,
    private activity: Activity,
    /** A task's short name: WRK-12. */
    private name: (taskId: string) => string,
  ) {}

  check(now: number): void {
    const running = runningEntry(this.r.timeentries.values());
    if (this.#shown && this.#shown.entry !== running?.id) {
      dismiss(TOAST);
      this.#shown = null;
    }
    if (!running?.task_id) return;
    const since = idleSince(running, Math.max(this.activity.last, newestChange(this.r)), now);
    if (since === null || this.#shown?.since === since) return;
    this.#shown = { entry: running.id, since };
    const at = new Date(since).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
    toast(`Still on ${this.name(running.task_id)}? Nothing has happened in slate since ${at}.`, {
      id: TOAST,
      duration: 0,
      action: { label: `Stop at ${at}`, run: () => void stopTimer(this.r, since) },
    });
  }
}
