// His settings for planning a day, kept in one synced row (SETTINGS_ID).
// Nothing here has a default: a field is null until he sets it, and the
// feature that needs it asks him to.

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
