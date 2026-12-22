// Reads the quick-add line: "Renew car registration !high #errand fri @home"
// becomes the title "Renew car registration" with priority, label, due date
// and project set. Each recognised word becomes a token the box highlights;
// anything not recognised stays in the title.
//
//   !urgent !high !medium !low !none (or !u !h !m !l, !1 to !4)
//   #label         an existing label, or a new one made on create
//   @project       a project in the space, or an area; its name without spaces works
//   due            today, tomorrow, a weekday (mon, friday), "next fri",
//                  dec 11, 11 dec, 12/11, 2026-12-11
//   time           10:00, 9:30, 3pm, 9:30pm, "at 3pm": plans it for then.
//                  With a time, the day is the day to do it (do_on), not
//                  a due day; with no day, it's today.
//   repeat         daily, every day, every weekday, every mon wed, 3x a week:
//                  makes a habit with that schedule instead of a task.

import { tidyMarks, type TextMark } from 'mica';
import type { Replica } from './replica.svelte';
import type { TaskStatus, TaskKind, Interest, Label, Priority, Project, Schedule } from './types';
import { isoDate } from './view';

export type TokenKind = 'priority' | 'label' | 'project' | 'due' | 'at' | 'repeat';

export interface Token {
  kind: TokenKind;
  start: number;
  end: number;
  text: string;
}

export interface Parsed {
  title: string;
  priority: Priority | null;
  /** Existing labels named with #. */
  labels: Label[];
  /** # names with no label yet; made when the task is created. */
  newLabels: string[];
  project: Project | null;
  /** An area named with @, when no topic goes by that name. */
  area: Interest | null;
  due: string | null;
  /** The day to do it, set when a time is given. */
  doOn: string | null;
  /** 24-hour HH:MM to do it. */
  doAt: string | null;
  /** A repeat: the line makes a habit on this schedule instead of a task. */
  repeat: Schedule | null;
  tokens: Token[];
}

const PRIORITIES: Record<string, Priority> = {
  urgent: 1, u: 1, '1': 1,
  high: 2, h: 2, '2': 2,
  medium: 3, med: 3, m: 3, '3': 3,
  low: 4, l: 4, '4': 4,
  none: 0, no: 0, '0': 0,
};

const WEEKDAYS = ['sunday', 'monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday'];
const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];

function weekday(word: string): number {
  const w = word.toLowerCase();
  if (w.length < 3) return -1;
  return WEEKDAYS.findIndex((d) => d.startsWith(w) && (w.length >= 3));
}

function month(word: string): number {
  const w = word.toLowerCase().replace(/\.$/, '');
  if (w.length < 3) return -1;
  return MONTHS.findIndex((m) => w.startsWith(m) && 'january february march april may june july august september october november december'.includes(w));
}

function addDays(d: Date, n: number): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
}

/** The next date with this month and day: this year, or next if it's passed. */
function nextDate(today: Date, m: number, day: number): string | null {
  if (day < 1 || day > 31) return null;
  let d = new Date(today.getFullYear(), m, day);
  if (d.getMonth() !== m) return null;
  if (d < new Date(today.getFullYear(), today.getMonth(), today.getDate())) d = new Date(today.getFullYear() + 1, m, day);
  return isoDate(d);
}

interface Word {
  text: string;
  start: number;
  end: number;
}

/** Tries to read a due date starting at words[i]; returns it and how many words it took. */
function readDue(words: Word[], i: number, today: Date): { due: string; take: number } | null {
  const w = words[i]!.text.toLowerCase();
  const next = words[i + 1]?.text;
  if (w === 'today' || w === 'tod') return { due: isoDate(today), take: 1 };
  if (w === 'tomorrow' || w === 'tmr' || w === 'tmrw') return { due: isoDate(addDays(today, 1)), take: 1 };
  if (w === 'next' && next && weekday(next) !== -1) {
    const ahead = (weekday(next) - today.getDay() + 7) % 7 || 7;
    return { due: isoDate(addDays(today, ahead + 7)), take: 2 };
  }
  const wd = weekday(w);
  if (wd !== -1) {
    const ahead = (wd - today.getDay() + 7) % 7;
    return { due: isoDate(addDays(today, ahead)), take: 1 };
  }
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(w);
  if (iso) {
    const d = new Date(+iso[1]!, +iso[2]! - 1, +iso[3]!);
    return isoDate(d) === w ? { due: w, take: 1 } : null;
  }
  const md = /^(\d{1,2})\/(\d{1,2})$/.exec(w);
  if (md) {
    const due = nextDate(today, +md[1]! - 1, +md[2]!);
    return due ? { due, take: 1 } : null;
  }
  const m = month(w);
  if (m !== -1 && next && /^\d{1,2}(st|nd|rd|th)?$/i.test(next)) {
    const due = nextDate(today, m, parseInt(next, 10));
    return due ? { due, take: 2 } : null;
  }
  if (/^\d{1,2}(st|nd|rd|th)?$/i.test(w) && next && month(next) !== -1) {
    const due = nextDate(today, month(next), parseInt(w, 10));
    return due ? { due, take: 2 } : null;
  }
  return null;
}

/** A time of day as 24-hour HH:MM, from 10:00, 9:30, 3pm or 9:30pm. */
export function readClock(word: string): string | null {
  const m = /^(\d{1,2})(?::(\d{2}))?(am|pm)?$/i.exec(word);
  if (!m || (!m[2] && !m[3])) return null;
  let h = +m[1]!;
  const min = m[2] ? +m[2] : 0;
  if (min > 59) return null;
  if (m[3]) {
    if (h < 1 || h > 12) return null;
    h = (h % 12) + (m[3].toLowerCase() === 'pm' ? 12 : 0);
  } else if (h > 23) return null;
  return `${String(h).padStart(2, '0')}:${String(min).padStart(2, '0')}`;
}

/** A time starting at words[i], with or without "at" before it. */
function readAt(words: Word[], i: number): { at: string; take: number } | null {
  const w = words[i]!.text;
  if (w.toLowerCase() === 'at' && words[i + 1]) {
    const at = readClock(words[i + 1]!.text);
    return at ? { at, take: 2 } : null;
  }
  const at = readClock(w);
  return at ? { at, take: 1 } : null;
}

/** A repeat starting at words[i], as a habit's schedule. */
function readRepeat(words: Word[], i: number): { repeat: Schedule; take: number } | null {
  const w = (k: number) => words[i + k]?.text.toLowerCase().replace(/,$/, '') ?? '';
  if (w(0) === 'daily') return { repeat: { every: 'day' }, take: 1 };
  if (w(0) === 'every') {
    if (w(1) === 'day') return { repeat: { every: 'day' }, take: 2 };
    if (w(1) === 'weekday' || w(1) === 'weekdays') return { repeat: { days: [1, 2, 3, 4, 5] }, take: 2 };
    const days: number[] = [];
    let k = 1;
    for (; words[i + k]; k++) {
      const d = weekday(w(k));
      if (d === -1) break;
      days.push(d === 0 ? 7 : d); // Monday = 1 ... Sunday = 7
    }
    if (days.length) return { repeat: { days: [...new Set(days)].sort((a, b) => a - b) }, take: k };
    return null;
  }
  // 3x a week, 3 times a week
  const n = /^(\d)x?$/.exec(w(0));
  if (n && +n[1]! >= 1 && +n[1]! <= 7) {
    const x = w(0).endsWith('x');
    const rest = x ? [w(1), w(2)] : [w(1), w(2), w(3)];
    const want = x ? ['a', 'week'] : ['times', 'a', 'week'];
    if (rest.join(' ') === want.join(' ')) return { repeat: { per_week: +n[1]! }, take: rest.length + 1 };
  }
  return null;
}

const squash = (s: string) => s.toLowerCase().replace(/[\s_-]+/g, '');

export function parseQuickAdd(
  text: string,
  ctx: { labels: Label[]; projects: Project[]; areas?: Interest[]; today: Date; note?: boolean },
): Parsed {
  const words: Word[] = [];
  for (const m of text.matchAll(/\S+/g)) words.push({ text: m[0], start: m.index, end: m.index + m[0].length });

  const out: Parsed = {
    title: '',
    priority: null,
    labels: [],
    newLabels: [],
    project: null,
    area: null,
    due: null,
    doOn: null,
    doAt: null,
    repeat: null,
    tokens: [],
  };
  const used = new Set<number>();
  const token = (kind: TokenKind, from: number, take: number) => {
    for (let k = from; k < from + take; k++) used.add(k);
    out.tokens.push({
      kind,
      start: words[from]!.start,
      end: words[from + take - 1]!.end,
      text: text.slice(words[from]!.start, words[from + take - 1]!.end),
    });
  };

  for (let i = 0; i < words.length; i++) {
    const w = words[i]!.text;
    // A note keeps no priority or due day, so its words stay in its title.
    if (!ctx.note && w.length > 1 && w.startsWith('!')) {
      const p = PRIORITIES[w.slice(1).toLowerCase()];
      if (p !== undefined) {
        out.priority = p;
        token('priority', i, 1);
      }
      continue;
    }
    if (w.length > 1 && w.startsWith('#')) {
      const name = w.slice(1);
      const label = ctx.labels.find((l) => l.name.toLowerCase() === name.toLowerCase() || squash(l.name) === squash(name));
      if (label) {
        if (!out.labels.includes(label)) out.labels.push(label);
      } else if (!out.newLabels.some((n) => n.toLowerCase() === name.toLowerCase())) {
        out.newLabels.push(name);
      }
      token('label', i, 1);
      continue;
    }
    if (w.length > 1 && w.startsWith('@')) {
      const name = squash(w.slice(1));
      const areas = ctx.areas ?? [];
      const same = (x: { name: string }) => squash(x.name) === name;
      const starts = (x: { name: string }) => squash(x.name).startsWith(name);
      // The whole name wins over the start of one, and a topic over an area.
      const project = ctx.projects.find(same) ?? (areas.some(same) ? undefined : ctx.projects.find(starts));
      const area = project ? undefined : (areas.find(same) ?? areas.find(starts));
      if (project || area) {
        out.project = project ?? null;
        out.area = area ?? null;
        token('project', i, 1);
      }
      continue;
    }
    // A due date never starts the title: "Monday standup notes" stays a title.
    if (i > 0 && !ctx.note) {
      const due = readDue(words, i, ctx.today);
      if (due) {
        out.due = due.due;
        token('due', i, due.take);
        i += due.take - 1;
        continue;
      }
      const at = readAt(words, i);
      if (at) {
        out.doAt = at.at;
        token('at', i, at.take);
        i += at.take - 1;
        continue;
      }
      const repeat = readRepeat(words, i);
      if (repeat) {
        out.repeat = repeat.repeat;
        token('repeat', i, repeat.take);
        i += repeat.take - 1;
      }
    }
  }
  // With a time, the day named is the day to do it, not a due day.
  if (out.doAt) {
    out.doOn = out.due ?? isoDate(ctx.today);
    out.due = null;
  }

  out.title = words
    .filter((_, k) => !used.has(k))
    .map((w) => w.text)
    .join(' ');
  return out;
}

// mica's label hues (--mica-label-*), stored as colours so the CLI and agents see them too.
const LABEL_COLORS = ['#0090ff', '#f76b15', '#12a594', '#d6409f', '#8e4ec6', '#30a46c', '#ffc53d', '#e5484d'];

/** A colour for a label made from quick-add, steady for the same name. */
export function labelColor(name: string): string {
  let h = 0;
  for (const ch of name.toLowerCase()) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return LABEL_COLORS[h % LABEL_COLORS.length]!;
}

export interface NewTask {
  spaceId: string;
  status: TaskStatus;
  /** Set from the priority chip; wins over a !word. */
  priority?: Priority | null;
  notes: string;
  /** The project being looked at; a @project in the text wins. */
  projectId?: string | null;
  /** A note keeps no priority or due day. */
  kind?: TaskKind;
  /** The interest being looked at: a task with no project goes under it. A task in a project takes its project's. */
  interestId?: string | null;
  /** Minutes; a note takes none. */
  estimate?: number | null;
}

/**
 * Makes the task the quick-add box describes, and any #labels it names
 * that don't exist yet. Returns the new task's id, or null with no title.
 */
export function createTask(r: Replica, parsed: Parsed, opts: NewTask): string | null {
  const title = parsed.title.trim();
  if (!title) return null;
  const labels = parsed.labels.map((l) => l.id);
  for (const name of parsed.newLabels) {
    labels.push(r.create('label', { space_id: opts.spaceId, name, color: labelColor(name) }));
  }
  const note = opts.kind === 'note';
  const projectId = parsed.project?.id ?? opts.projectId ?? null;
  return r.create('task', {
    space_id: opts.spaceId,
    kind: opts.kind ?? 'task',
    project_id: projectId,
    interest_id: projectId ? null : (opts.interestId ?? null),
    title,
    description: opts.notes.trim(),
    status: note ? 'todo' : opts.status,
    priority: note ? 0 : (opts.priority ?? parsed.priority ?? 0),
    labels,
    due: note ? null : parsed.due,
    do_on: note ? null : parsed.doOn,
    do_at: note ? null : parsed.doAt,
    estimate: note ? null : (opts.estimate ?? null),
  });
}

/** How the title field colours each kind of token. */
const TOKEN_COLORS: Record<TokenKind, string> = {
  priority: 'var(--mica-warn-text)',
  label: 'var(--mica-ok-text)',
  due: 'var(--mica-primary)',
  at: 'var(--mica-primary)',
  repeat: 'var(--mica-ok-text)',
  project: 'pink',
};

/** The tokens as marks for mica's TextField `highlight`, each with its kind. */
export function tokenMarks(text: string, tokens: Token[]): TextMark[] {
  return tidyMarks(
    text,
    tokens.map((t) => ({ start: t.start, end: t.end, kind: t.kind, color: TOKEN_COLORS[t.kind] })),
  );
}

/** "Fri, Dec 11" for a YYYY-MM-DD date. */
export function dayName(iso: string): string {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y!, m! - 1, d!).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
}
