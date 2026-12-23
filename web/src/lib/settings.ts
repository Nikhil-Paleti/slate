// His settings for planning a day, kept in one synced row (SETTINGS_ID).
// Nothing here has a default: a field is null until he sets it, and the
// feature that needs it asks him to. Some are exceptions: weeks start on
// Monday until he picks a day, tasks open as a full page until he picks the
// side bar, topics and spaces open on their canvas until he picks a view,
// subtasks start folded until he turns that off, and the app is blue until he
// picks a color.

import type { Accent } from 'mica';
import type { Replica } from './replica.svelte';
import { DEFAULT_THEME, isAccent } from './theme';
import { SETTINGS_ID, blank, type SpaceView, type OpenIn, type Setting, type TopicView } from './types';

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

/** The longest auto-archive delay the server takes, in days (ten years). */
export const MAX_ARCHIVE_DAYS = 3653;

/** The largest limit on a picture the server takes, in MB. */
export const MAX_FILE_MB = 10_000;

/** Reads a typed number: a whole one from 1 to `max`, blank for none, or undefined if it can't be one. */
export function wholeOf(text: string, max: number): number | null | undefined {
  const t = text.trim();
  if (!t) return null;
  if (!/^\d+$/.test(t)) return undefined;
  const n = +t;
  return n >= 1 && n <= max ? n : undefined;
}

/** Sets or clears one of the numbers; false for one the server won't take. */
function setNumber(r: Replica, field: 'archive_after_days' | 'file_max_mb' | 'remove_files_after_days', n: number | null, max: number): boolean {
  if (n !== null && !(Number.isInteger(n) && n >= 1 && n <= max)) return false;
  if ((settingsOf(r)[field] ?? null) !== n) r.edit('setting', SETTINGS_ID, { [field]: n });
  return true;
}

/** Sets or clears how many days after closing work is archived. */
export const setArchiveAfter = (r: Replica, days: number | null) => setNumber(r, 'archive_after_days', days, MAX_ARCHIVE_DAYS);
/** Sets or clears the largest picture slate takes, in MB. */
export const setFileMaxMb = (r: Replica, mb: number | null) => setNumber(r, 'file_max_mb', mb, MAX_FILE_MB);
/** Sets or clears how many days after nothing shows it a picture is removed. */
export const setRemoveFilesAfter = (r: Replica, days: number | null) => setNumber(r, 'remove_files_after_days', days, MAX_ARCHIVE_DAYS);

/** How a task or note opens: over the whole page until he picks the side bar. */
export function openInOf(r: Replica): OpenIn {
  return settingsOf(r).open_in === 'side' ? 'side' : 'page';
}

/** Sets how a task or note opens. */
export function setOpenIn(r: Replica, how: OpenIn): void {
  if ((settingsOf(r).open_in ?? null) !== how) r.edit('setting', SETTINGS_ID, { open_in: how });
}

/** Whether subtasks show in a list or on a card without opening their task there first: off until he turns it on. */
export function expandSubtasksOf(r: Replica): boolean {
  return settingsOf(r).expand_subtasks === true;
}

/** Sets whether subtasks start expanded. */
export function setExpandSubtasks(r: Replica, on: boolean): void {
  if (expandSubtasksOf(r) !== on) r.edit('setting', SETTINGS_ID, { expand_subtasks: on });
}

/** The view a topic opens in until he switches it there: the canvas until he picks one. */
export function topicViewOf(r: Replica): TopicView {
  return settingsOf(r).topic_view ?? 'canvas';
}

/** Sets the view topics open in. */
export function setTopicView(r: Replica, view: TopicView): void {
  if ((settingsOf(r).topic_view ?? null) !== view) r.edit('setting', SETTINGS_ID, { topic_view: view });
}

/** The view a space opens in until he switches it there: the canvas until he picks one. */
export function spaceViewOf(r: Replica): SpaceView {
  return settingsOf(r).space_view ?? 'canvas';
}

/** Sets the view spaces open in. */
export function setSpaceView(r: Replica, view: SpaceView): void {
  if ((settingsOf(r).space_view ?? null) !== view) r.edit('setting', SETTINGS_ID, { space_view: view });
}

/** The app's one theme color, on every device: blue until he picks one. */
export function themeColorOf(r: Replica): Accent {
  const color = settingsOf(r).theme_color;
  return isAccent(color) ? color : DEFAULT_THEME;
}

/** Sets the app's theme color. */
export function setThemeColor(r: Replica, color: Accent): void {
  if ((settingsOf(r).theme_color ?? null) !== color) r.edit('setting', SETTINGS_ID, { theme_color: color });
}
