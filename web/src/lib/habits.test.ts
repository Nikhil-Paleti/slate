import { describe, expect, it } from 'vitest';
import {
  activeHabits,
  addDays,
  checkIn,
  checkinId,
  dayMark,
  dayName,
  habitDay,
  habitHue,
  HABIT_HUES,
  nextHue,
  habitStats,
  scheduleText,
  stripMarks,
  stats,
  tap,
  weekStart,
  weekday,
  weekdayRates,
  type Day,
} from './habits';
import { Replica } from './replica.svelte';
import { MemoryStore } from './persist';
import { blank, type Habit, type Schedule } from './types';

// The server's cases (src/habits.rs). 2026-12-07 is a Monday.
const d = (n: number) => `2026-12-${String(n).padStart(2, '0')}`;

function ticks(done: number[], skipped: number[] = []): Map<string, Day> {
  const m = new Map<string, Day>();
  for (const x of done) m.set(d(x), { count: 1, skipped: false });
  for (const x of skipped) m.set(d(x), { count: 0, skipped: true });
  return m;
}

const run = (s: Schedule, done: number[], skipped: number[], today: number) => {
  const st = stats(s, 1, null, ticks(done, skipped), d(today));
  return [st.current, st.best];
};

describe('habit days', () => {
  it('counts dates the server way', () => {
    expect(weekday('2026-12-07')).toBe(1);
    expect(weekday('2026-12-13')).toBe(7);
    expect(weekStart('2026-12-13')).toBe('2026-12-07');
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
    expect(addDays('2026-03-01', -1)).toBe('2026-02-28');
    expect(checkinId('h1', '2026-12-07')).toBe('h1_20261207');
  });

  it('ends the day at 4 AM', () => {
    expect(habitDay(new Date(2026, 11, 7, 3, 59))).toBe('2026-12-06');
    expect(habitDay(new Date(2026, 11, 7, 4, 0))).toBe('2026-12-07');
    expect(habitDay(new Date(2026, 0, 1, 1, 0))).toBe('2025-12-31');
  });

  it('still ends the day at 4 AM on the nights the clocks change', () => {
    const was = process.env.TZ;
    process.env.TZ = 'America/Los_Angeles';
    try {
      // Clocks go forward at 2 AM on March 8, 2026 and back on November 1.
      expect(habitDay(new Date('2026-03-08T04:30:00-07:00'))).toBe('2026-03-08');
      expect(habitDay(new Date('2026-11-01T03:30:00-08:00'))).toBe('2026-10-31');
    } finally {
      process.env.TZ = was;
    }
  });
});

describe('streaks', () => {
  it('daily', () => {
    const every: Schedule = { every: 'day' };
    expect(run(every, [7, 8, 9], [], 10)).toEqual([3, 3]);
    expect(run(every, [7, 8, 9, 10], [], 10)).toEqual([4, 4]);
    expect(run(every, [5, 6, 7, 8, 10], [], 11)).toEqual([1, 4]);
    expect(run(every, [7, 9, 10], [8], 10)).toEqual([3, 3]);
    expect(run(every, [7, 8], [], 10)).toEqual([0, 2]);
    expect(run(every, [], [], 10)).toEqual([0, 0]);
  });

  it('set days pass over the others', () => {
    const mwf: Schedule = { days: [1, 3, 5] };
    expect(run(mwf, [7, 9, 11], [], 13)).toEqual([3, 3]);
    expect(run(mwf, [7, 9, 11], [], 14)).toEqual([3, 3]);
    expect(run(mwf, [7, 11], [], 13)).toEqual([1, 1]);
    expect(stats(mwf, 1, null, ticks([7]), d(8)).today.due).toBe(false);
    expect(stats(mwf, 1, null, ticks([7]), d(9)).today.due).toBe(true);
  });

  it('weekly', () => {
    const three: Schedule = { per_week: 3 };
    let st = stats(three, 1, null, ticks([7, 8, 9, 14, 16, 18, 21]), d(23));
    expect([st.unit, st.current, st.best, st.weekDone]).toEqual(['week', 2, 2, 1]);
    expect(st.today.due).toBe(true);
    st = stats(three, 1, null, ticks([7, 8, 9, 14, 16]), d(23));
    expect([st.current, st.best]).toEqual([0, 1]);
    st = stats(three, 1, null, ticks([7, 8, 9, 14, 16], [17]), d(23));
    expect([st.current, st.best]).toEqual([1, 1]);
    expect(stats(three, 1, null, ticks([21, 22, 23]), d(24)).today.due).toBe(false);
    st = stats(three, 1, null, ticks([21, 22, 23]), d(23));
    expect(st.today.due && st.today.done).toBe(true);
  });

  it('targets, counts and a start day', () => {
    const days = new Map<string, Day>([
      [d(7), { count: 8, skipped: false }],
      [d(8), { count: 5, skipped: false }],
      [d(9), { count: 8, skipped: false }],
    ]);
    let st = stats({ every: 'day' }, 8, null, days, d(9));
    expect([st.current, st.best, st.today.count, st.today.done]).toEqual([1, 1, 8, true]);
    st = stats({ every: 'day' }, 8, d(5), days, d(9));
    expect(st.rate).toBe(2 / 5);
    st = stats({ every: 'day' }, 8, null, days, d(6));
    expect([st.current, st.best, st.rate]).toEqual([0, 0, null]);
  });

  it('leaves passed days out of the rate', () => {
    expect(stats({ every: 'day' }, 1, null, ticks([7, 8], [9]), d(11)).rate).toBe(2 / 3);
  });
});

describe('check-ins', () => {
  const setup = () => {
    const r = new Replica(new MemoryStore(), 'test');
    const h: Habit = { ...blank('habit', 'water'), space_id: 'p', name: 'Water', target: 3 };
    r.habits.set(h.id, h);
    return { r, h };
  };

  it('write one row per day, named by habit and date', () => {
    const { r, h } = setup();
    tap(r, h, d(7));
    tap(r, h, d(7));
    const c = r.checkins.get('water_20261207')!;
    expect([c.habit_id, c.date, c.count, c.skipped]).toEqual(['water', d(7), 2, false]);
    tap(r, h, d(7));
    expect(habitStats(r, h, d(7)).today.done).toBe(true);
    tap(r, h, d(7));
    expect(r.checkins.get('water_20261207')!.count).toBe(0);
    // habit_id and date are only sent for a new row.
    expect(r.outbox.filter((o) => o.field === 'habit_id')).toHaveLength(1);
  });

  it("marks each day's ring with the habits due or done that day", () => {
    const { r, h } = setup();
    const gym: Habit = { ...blank('habit', 'gym'), name: 'Gym', color: 'orange', schedule: { days: [1] } };
    const later: Habit = { ...blank('habit', 'new'), name: 'New', color: 'pink', starts: d(9) };
    r.habits.set(gym.id, gym);
    r.edit('habit', 'water', { color: 'teal' });
    const water = r.habits.get('water')!;
    checkIn(r, water, d(7), { count: 3 });
    // Dec 7 is a Monday: water done, gym due; the new habit hasn't started.
    expect(stripMarks(r, [water, gym, later], d(7))).toEqual([
      { color: 'teal', done: true },
      { color: 'orange', done: false },
    ]);
    // Tuesday: gym isn't due.
    expect(stripMarks(r, [water, gym, later], d(8))).toEqual([{ color: 'teal', done: false }]);
    expect(h.id).toBe('water');
  });

  it('a skip clears the count and a count clears the skip', () => {
    const { r, h } = setup();
    checkIn(r, h, d(8), { count: 2 });
    checkIn(r, h, d(8), { skipped: true });
    expect(r.checkins.get('water_20261208')).toMatchObject({ count: 0, skipped: true });
    checkIn(r, h, d(8), { count: 1 });
    expect(r.checkins.get('water_20261208')).toMatchObject({ count: 1, skipped: false });
  });

  it('marks each day for the day grids and the weekday bars', () => {
    const { r, h } = setup();
    const gym: Habit = { ...blank('habit', 'gym'), name: 'Gym', schedule: { days: [1] } };
    checkIn(r, h, d(7), { count: 3 });
    checkIn(r, h, d(8), { count: 1 });
    checkIn(r, h, d(9), { skipped: true });
    expect([d(7), d(8), d(9), d(10)].map((x) => dayMark(r, h, x))).toEqual(['done', 'some', 'skipped', 'empty']);
    // Gym is only due on Mondays.
    expect(dayMark(r, gym, d(8))).toBe('off');
    expect(dayName(r, h, d(8), 'some')).toMatch(/Dec 8, 2026: 1 of 3$/);
    // Up to Monday the 14th: Monday done, Tuesday not, Wednesday skipped and
    // left out, Thursday to Sunday missed, and today not counted yet.
    expect(weekdayRates(r, h, d(14))).toEqual([0, 1, 0, null, 0, 0, 0]);
    expect(weekdayRates(r, gym, d(14))).toEqual([null, null, null, null, null, null, null]);
  });

  it('names schedules and lists live habits in order', () => {
    expect(scheduleText({ schedule: { days: [1, 3, 5] }, target: 1 })).toBe('Mon Wed Fri');
    expect(scheduleText({ schedule: { per_week: 3 }, target: 8 })).toBe('3× a week, 8× a day');
    const hs = [
      { ...blank('habit', 'b'), position: 'b' },
      { ...blank('habit', 'a'), position: 'a' },
      { ...blank('habit', 'x'), archived: true },
      { ...blank('habit', 'y'), deleted: true },
    ];
    expect(activeHabits(hs).map((h) => h.id)).toEqual(['a', 'b']);
  });
});

describe('habit hues', () => {
  const habit = (id: string, more: Partial<Habit> = {}): Habit => ({ ...blank('habit', id), ...more });

  it("keeps a habit's own color and works one out from the id otherwise", () => {
    expect(habitHue(habit('read', { color: 'pink' }))).toBe('pink');
    expect(habitHue(habit('read', { color: 'gray' }))).toBe('gray');
    const picked = habitHue(habit('read'));
    expect(HABIT_HUES).toContain(picked);
    expect(habitHue(habit('read'))).toBe(picked);
    expect(habitHue(habit('read', { color: 'chartreuse' }))).toBe(picked);
  });

  it('gives a new habit the least used hue', () => {
    expect(nextHue([])).toBe('blue');
    const hs = [habit('a', { color: 'blue' }), habit('b', { color: 'orange' }), habit('c', { color: 'blue', archived: true })];
    expect(nextHue(hs)).toBe('teal');
    const all = HABIT_HUES.map((c, i) => habit(`h${i}`, { color: c }));
    expect(nextHue([...all, habit('x', { color: 'blue' })])).toBe('orange');
  });
});
