// Reads the quick-add line: "Renew car registration 45m fri !high @home"
// becomes the title "Renew car registration" with its estimate, day, priority
// and topic set. Each recognised word becomes a token the box highlights;
// anything not recognised stays in the title. The slate command reads a line
// the same way (cli/src/quickadd.rs).
//
//   estimate       45m, 2h, 1h30, 1h 30m
//   day            the day to do it: today, tomorrow, a weekday (mon,
//                  friday), "next fri", dec 11, 11 dec, 12/11, 2026-12-11
//   due day        the deadline: due fri, due dec 11
//   time           10:00, 9:30, 3pm, 9:30pm, "at 3pm": that time on its
//                  day, today with none
//   !urgent !high !medium !low !none (or !u !h !m !l, !1 to !4)
//   #label         an existing label, or a new one made on create
//   @topic       a topic, or a space; its name without spaces works
//   repeat         daily, every day, every weekday, every mon wed, 3x a week:
//                  makes a habit with that schedule instead of a task.
//
// Only the first of an estimate, day, deadline and time counts.

import { parseDuration, tidyMarks, type TextMark } from 'mica';
import { MAX_ESTIMATE } from './actions';
import type { Replica } from './replica.svelte';
import type { TaskStatus, TaskKind, Space, Label, Priority, Topic, Schedule } from './types';
import { isoDate } from './view';

export type TokenKind = 'priority' | 'label' | 'topic' | 'estimate' | 'day' | 'due' | 'at' | 'repeat';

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
  topic: Topic | null;
  /** A space named with @, when no topic goes by that name. */
  space: Space | null;
  /** Minutes. */
  estimate: number | null;
  /** The deadline, after "due". */
  due: string | null;
  /** The day to do it. */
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

/** An estimate starting at words[i], which needs its unit: 45m, 2h, 1h30, 1h 30m. */
function readEstimate(words: Word[], i: number): { minutes: number; take: number } | null {
  const length = (text: string) => {
    const m = /^\d.*[hm]/i.test(text) ? parseDuration(text) : null;
    return m !== null && m >= 1 && m <= MAX_ESTIMATE ? m : null;
  };
  const [w, next] = [words[i]!.text, words[i + 1]?.text];
  if (next && /^\d+h$/i.test(w) && /^[0-5]?\dm$/i.test(next)) {
    const minutes = length(`${w} ${next}`);
    if (minutes) return { minutes, take: 2 };
  }
  const minutes = length(w);
  return minutes ? { minutes, take: 1 } : null;
}

/** Tries to read a day starting at words[i]; returns it and how many words it took. */
function readDay(words: Word[], i: number, today: Date): { day: string; take: number } | null {
  const w = words[i]?.text.toLowerCase();
  if (!w) return null;
  const next = words[i + 1]?.text;
  if (w === 'today' || w === 'tod') return { day: isoDate(today), take: 1 };
  if (w === 'tomorrow' || w === 'tmr' || w === 'tmrw') return { day: isoDate(addDays(today, 1)), take: 1 };
  if (w === 'next' && next && weekday(next) !== -1) {
    const ahead = (weekday(next) - today.getDay() + 7) % 7 || 7;
    return { day: isoDate(addDays(today, ahead + 7)), take: 2 };
  }
  const wd = weekday(w);
  if (wd !== -1) {
    const ahead = (wd - today.getDay() + 7) % 7;
    return { day: isoDate(addDays(today, ahead)), take: 1 };
  }
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(w);
  if (iso) {
    const d = new Date(+iso[1]!, +iso[2]! - 1, +iso[3]!);
    return isoDate(d) === w ? { day: w, take: 1 } : null;
  }
  const md = /^(\d{1,2})\/(\d{1,2})$/.exec(w);
  if (md) {
    const day = nextDate(today, +md[1]! - 1, +md[2]!);
    return day ? { day, take: 1 } : null;
  }
  const m = month(w);
  if (m !== -1 && next && /^\d{1,2}(st|nd|rd|th)?$/i.test(next)) {
    const day = nextDate(today, m, parseInt(next, 10));
    return day ? { day, take: 2 } : null;
  }
  if (/^\d{1,2}(st|nd|rd|th)?$/i.test(w) && next && month(next) !== -1) {
    const day = nextDate(today, month(next), parseInt(w, 10));
    return day ? { day, take: 2 } : null;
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
  ctx: { labels: Label[]; topics: Topic[]; spaces?: Space[]; today: Date; note?: boolean },
): Parsed {
  const words: Word[] = [];
  for (const m of text.matchAll(/\S+/g)) words.push({ text: m[0], start: m.index, end: m.index + m[0].length });

  const out: Parsed = {
    title: '',
    priority: null,
    labels: [],
    newLabels: [],
    topic: null,
    space: null,
    estimate: null,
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

  /** Reads an estimate, a day, a deadline, a time or a repeat at words[i]; returns how many more words it took. */
  function readPlan(i: number): number {
    const read = (kind: TokenKind, take: number) => {
      token(kind, i, take);
      return take - 1;
    };
    const length = out.estimate === null ? readEstimate(words, i) : null;
    if (length) {
      out.estimate = length.minutes;
      return read('estimate', length.take);
    }
    if (words[i]!.text.toLowerCase() === 'due') {
      const due = out.due === null ? readDay(words, i + 1, ctx.today) : null;
      if (!due) return 0;
      out.due = due.day;
      return read('due', due.take + 1);
    }
    const day = out.doOn === null ? readDay(words, i, ctx.today) : null;
    if (day) {
      out.doOn = day.day;
      return read('day', day.take);
    }
    const at = out.doAt === null ? readAt(words, i) : null;
    if (at) {
      out.doAt = at.at;
      return read('at', at.take);
    }
    const repeat = readRepeat(words, i);
    if (!repeat) return 0;
    out.repeat = repeat.repeat;
    return read('repeat', repeat.take);
  }

  for (let i = 0; i < words.length; i++) {
    const w = words[i]!.text;
    // A note keeps no priority or plan, so its words stay in its title.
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
      const spaces = ctx.spaces ?? [];
      const same = (x: { name: string }) => squash(x.name) === name;
      const starts = (x: { name: string }) => squash(x.name).startsWith(name);
      // The whole name wins over the start of one, and a topic over a space.
      const topic = ctx.topics.find(same) ?? (spaces.some(same) ? undefined : ctx.topics.find(starts));
      const space = topic ? undefined : (spaces.find(same) ?? spaces.find(starts));
      if (topic || space) {
        out.topic = topic ?? null;
        out.space = space ?? null;
        token('topic', i, 1);
      }
      continue;
    }
    // A day or a length never starts the title: "Monday standup notes" stays a title.
    if (i > 0 && !ctx.note) i += readPlan(i);
  }
  // A time with no day is today's.
  if (out.doAt && !out.doOn) out.doOn = isoDate(ctx.today);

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
  status: TaskStatus;
  /** Set from the priority chip; wins over a !word. */
  priority?: Priority | null;
  notes: string;
  /** The topic being looked at; a @topic in the text wins. */
  topicId?: string | null;
  /** A note keeps no priority or due day. */
  kind?: TaskKind;
  /** The space being looked at: a task with no topic goes under it. A task in a topic takes its topic's. */
  spaceId?: string | null;
  /** Minutes, set beside the line; wins over one in it. A note takes none. */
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
    labels.push(r.create('label', { name, color: labelColor(name) }));
  }
  const note = opts.kind === 'note';
  const topicId = parsed.topic?.id ?? opts.topicId ?? null;
  return r.create('task', {
    kind: opts.kind ?? 'task',
    topic_id: topicId,
    space_id: topicId ? null : (opts.spaceId ?? null),
    title,
    description: opts.notes.trim(),
    status: note ? 'todo' : opts.status,
    priority: note ? 0 : (opts.priority ?? parsed.priority ?? 0),
    labels,
    due: note ? null : parsed.due,
    do_on: note ? null : parsed.doOn,
    do_at: note ? null : parsed.doAt,
    estimate: note ? null : (opts.estimate ?? parsed.estimate),
  });
}

/** How the title field colours each kind of token. */
const TOKEN_COLORS: Record<TokenKind, string> = {
  priority: 'var(--mica-warn-text)',
  label: 'var(--mica-ok-text)',
  estimate: 'var(--mica-primary)',
  day: 'var(--mica-primary)',
  due: 'var(--mica-primary)',
  at: 'var(--mica-primary)',
  repeat: 'var(--mica-ok-text)',
  topic: 'pink',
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
