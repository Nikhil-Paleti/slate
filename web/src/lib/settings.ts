// His settings for planning a day, kept in one synced row (SETTINGS_ID).
// Nothing here has a default: a field is null until he sets it, and the
// feature that needs it asks him to. The week start is the one exception:
// weeks start on Monday until he picks a day.

import type { Replica } from './replica.svelte';
import { SETTINGS_ID, blank, type Setting } from './types';

/** The settings row, or a blank one before he has set anything. */
export function settingsOf(r: Replica): Setting {
  const row = r.settings.get(SETTINGS_ID);
  return row && !row.deleted ? row : blank('setting', SETTINGS_ID);
}

/** True for a 24-hour HH:MM time, 00:00 to 23:59, as the server takes it. */
export function isClock(s: string): boolean {
  const m = /^(\d\d):(\d\d)$/.exec(s);
  return m !== null && +m[1]! < 24 && +m[2]! < 60;
}

/** Sets or clears the evening time; false for a time the server won't take. */
export function setEveningAt(r: Replica, at: string | null): boolean {
  if (at !== null && !isClock(at)) return false;
  if (settingsOf(r).evening_at !== at) r.edit('setting', SETTINGS_ID, { evening_at: at });
  return true;
}

/** The day his weeks start on, 0 Sunday to 6 Saturday: Monday until he picks one. */
export function weekStartOf(r: Replica): WeekDay {
  const n = settingsOf(r).week_start;
  return n !== null && n !== undefined && Number.isInteger(n) && n >= 0 && n <= 6 ? (n as WeekDay) : 1;
}

/** Sets or clears the day his weeks start on; false for anything but 0 to 6. */
export function setWeekStart(r: Replica, day: number | null): boolean {
  if (day !== null && !(Number.isInteger(day) && day >= 0 && day <= 6)) return false;
  if ((settingsOf(r).week_start ?? null) !== day) r.edit('setting', SETTINGS_ID, { week_start: day });
  return true;
}

/** A day of the week as mica numbers them: 0 Sunday to 6 Saturday. */
export type WeekDay = 0 | 1 | 2 | 3 | 4 | 5 | 6;

/** Day names by that number. */
export const WEEK_DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'] as const;
