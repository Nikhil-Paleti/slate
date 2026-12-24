import { splitMarks } from 'mica';
import { describe, expect, it } from 'vitest';
import { labelColor, parseQuickAdd, readClock, tokenMarks } from './quickadd';
import { blank, type Label, type Topic } from './types';

const SUN = new Date(2026, 11, 6); // Sunday, Dec 6, 2026
const labels: Label[] = [{ ...blank('label', 'e'), name: 'errand' }];
const topics: Topic[] = [
  { ...blank('topic', 'h'), name: 'Home' },
  { ...blank('topic', 'q'), name: 'Q1 planning' },
];
const parse = (t: string, today = SUN) => parseQuickAdd(t, { labels, topics, today });

describe('parseQuickAdd', () => {
  it('reads @ as a topic first, then a space, the whole name before its start', () => {
    const space = (id: string, name: string) => ({ ...blank('space', id), name });
    const spaces = [space('g', 'Garden'), space('a1', 'Home'), space('q2', 'Q1')];
    const read = (t: string) => {
      const p = parseQuickAdd(t, { labels, topics, spaces, today: SUN });
      return [p.topic?.id ?? null, p.space?.id ?? null];
    };
    expect(read('Sow beans @gar')).toEqual([null, 'g']);
    expect(read('Fix it @home')).toEqual(['h', null]);
    expect(read('Plan @q1')).toEqual([null, 'q2']);
    expect(read('Plan @q1p')).toEqual(['q', null]);
  });

  it('reads the example from the design', () => {
    const p = parse('Renew car registration 45m !high #errand fri @home due dec 24');
    expect(p.title).toBe('Renew car registration');
    expect(p.priority).toBe(2);
    expect(p.labels.map((l) => l.id)).toEqual(['e']);
    expect([p.estimate, p.doOn, p.due]).toEqual([45, '2026-12-11', '2026-12-24']);
    expect(p.topic?.id).toBe('h');
    expect(p.tokens.map((t) => [t.kind, t.text])).toEqual([
      ['estimate', '45m'],
      ['priority', '!high'],
      ['label', '#errand'],
      ['day', 'fri'],
      ['topic', '@home'],
      ['due', 'due dec 24'],
    ]);
  });

  it('reads the day to do it', () => {
    expect(parse('Pay rent today').doOn).toBe('2026-12-06');
    expect(parse('Pay rent tomorrow').doOn).toBe('2026-12-07');
    expect(parse('Pay rent sunday').doOn).toBe('2026-12-06');
    expect(parse('Pay rent next mon').doOn).toBe('2026-12-14');
    expect(parse('Pay rent dec 24').doOn).toBe('2026-12-24');
    expect(parse('Pay rent 3 jan').doOn).toBe('2027-01-03');
    expect(parse('Pay rent 1/15').doOn).toBe('2027-01-15');
    expect(parse('Pay rent 2027-02-01').doOn).toBe('2027-02-01');
    expect(parse('Pay rent 2027-02-31').doOn).toBeNull();
    expect(parse('Pay rent fri').due).toBeNull();
  });

  it('reads its first and last day, and colors them as one', () => {
    const p = parse('Paint the shed 6h wed-fri due dec 24');
    expect([p.title, p.estimate, p.doOn, p.doUntil, p.due]).toEqual(['Paint the shed', 360, '2026-12-09', '2026-12-11', '2026-12-24']);
    expect(p.tokens.find((t) => t.kind === 'day')?.text).toBe('wed-fri');
    // It never starts a title, and a repeat isn't one stretch of days.
    expect(parse('Mon-fri hours').doOn).toBeNull();
    expect(parse('Water the plants every mon-fri').doOn).toBeNull();
    // Only the first day counts.
    expect(parse('Pay rent fri or mon-tue')).toMatchObject({ doOn: '2026-12-11', doUntil: null });
  });

  it('reads a day after "due" as the deadline', () => {
    let p = parse('Pay rent due next mon');
    expect([p.title, p.doOn, p.due]).toEqual(['Pay rent', null, '2026-12-14']);
    p = parse('Pay what is due to the plumber fri');
    expect([p.title, p.doOn, p.due]).toEqual(['Pay what is due to the plumber', '2026-12-11', null]);
    expect(parse('Return what is due').title).toBe('Return what is due');
  });

  it('reads an estimate, with its unit', () => {
    const read = (t: string) => [parse(t).title, parse(t).estimate];
    expect(read('Buy screws 30m fri')).toEqual(['Buy screws', 30]);
    expect(read('Call the bank 1h30')).toEqual(['Call the bank', 90]);
    expect(read('Paint 1h 30m tomorrow')).toEqual(['Paint', 90]);
    expect(read('Paint 1.5H')).toEqual(['Paint', 90]);
    // A number alone, a time, days and more than the server takes aren't lengths.
    for (const t of ['Buy 12 eggs', 'Lay 2d', 'Sail 1000h', 'Wait 0m']) expect(read(t)).toEqual([t, null]);
    expect(read('Standup 10am')).toEqual(['Standup', null]);
    // It never starts the title.
    expect(read('2h hike')).toEqual(['2h hike', null]);
  });

  it('takes the first of each, and leaves a second one in the title', () => {
    const p = parse('Move the 1h class 30m from fri to mon due sat due sun 3pm 4pm');
    expect(p.title).toBe('Move the class 30m from to mon due sun 4pm');
    expect([p.estimate, p.doOn, p.due, p.doAt]).toEqual([60, '2026-12-11', '2026-12-12', '15:00']);
  });

  it('reads a time, on the day named or today', () => {
    let p = parse('Call the dentist fri 10:00');
    expect([p.title, p.due, p.doOn, p.doAt]).toEqual(['Call the dentist', null, '2026-12-11', '10:00']);
    p = parse('Standup at 9:30am');
    expect([p.title, p.doOn, p.doAt]).toEqual(['Standup', '2026-12-06', '09:30']);
    p = parse('Pick up the cake 3pm tomorrow due fri');
    expect([p.title, p.doOn, p.doAt, p.due]).toEqual(['Pick up the cake', '2026-12-07', '15:00', '2026-12-11']);
    // A time never starts the title, and a bare number isn't one.
    expect(parse('10am standup notes').title).toBe('10am standup notes');
    expect(parse('Buy 12 eggs').doAt).toBeNull();
  });

  it('reads a repeat, from the day in the title or today', () => {
    // Today is Sunday, December 6.
    const read = (t: string) => [parse(t).title, parse(t).repeat, parse(t).doOn];
    const week = (...days: number[]) => ({ every: 'week', days });
    expect(read('Take the trash out 5m every tue')).toEqual(['Take the trash out', week(2), '2026-12-08']);
    expect(read('Run every mon, wed fri')).toEqual(['Run', week(1, 3, 5), '2026-12-07']);
    expect(read('Run every sun and wed and stretch')).toEqual(['Run and stretch', week(3, 7), '2026-12-06']);
    expect(read('Standup notes every weekday')).toEqual(['Standup notes', week(1, 2, 3, 4, 5), '2026-12-07']);
    for (const t of ['Floss daily', 'Floss every day']) expect(read(t)).toEqual(['Floss', week(1, 2, 3, 4, 5, 6, 7), '2026-12-06']);
    // These go by the day it says, wherever that stands, or by today.
    for (const t of ['Plan every week', 'Plan weekly']) expect(read(t)).toEqual(['Plan', week(7), '2026-12-06']);
    expect(read('Pay the bills monthly dec 31')).toEqual(['Pay the bills', { every: 'month', day: 31 }, '2026-12-31']);
    expect(read('Pay the bills every month')).toEqual(['Pay the bills', { every: 'month', day: 6 }, '2026-12-06']);
    expect(read('Taxes 4/15 every year')).toEqual(['Taxes', { every: 'year', month: 4, day: 15 }, '2027-04-15']);
    expect(read('Taxes yearly').slice(1)).toEqual([{ every: 'year', month: 12, day: 6 }, '2026-12-06']);
    // A day that isn't one of its own moves to the next that is, with the rest of its days.
    expect(parse('Clean every tue 3pm wed-thu')).toMatchObject({ doOn: '2026-12-15', doUntil: '2026-12-16', doAt: '15:00' });
    expect(parse('Clean every tue').tokens.at(-1)).toMatchObject({ kind: 'repeat', text: 'every tue' });
    // Only the first counts, and these are only words.
    expect(read('Run every mon every tue').slice(0, 2)).toEqual(['Run every', week(1)]);
    for (const t of ['every day counts', 'Read every', 'Read every page', 'Climb 3x a week', 'Weekly review', 'Read the month']) expect(read(t)).toEqual([t, null, null]);
  });

  it('reads times of day', () => {
    expect(['10:00', '9:30', '3pm', '9:30pm', '12am', '12pm', '23:59'].map(readClock)).toEqual([
      '10:00',
      '09:30',
      '15:00',
      '21:30',
      '00:00',
      '12:00',
      '23:59',
    ]);
    expect(['24:00', '13pm', '9', '9:60', 'noon'].map(readClock)).toEqual([null, null, null, null, null]);
  });

  it('leaves the title alone where nothing matches', () => {
    const p = parse('Monday standup notes @nowhere !soon');
    expect(p.title).toBe('Monday standup notes @nowhere !soon');
    expect(p.doOn).toBeNull();
    expect(p.priority).toBeNull();
    expect(p.topic).toBeNull();
  });

  it('matches topics without spaces and keeps new labels for later', () => {
    const p = parse('Draft goals @q1 #planning #Planning !1');
    expect(p.topic?.id).toBe('q');
    expect(p.newLabels).toEqual(['planning']);
    expect(p.priority).toBe(1);
  });
});

describe('labels and marks', () => {
  it('gives a new label a color, the same each time', () => {
    expect(labelColor('health')).toMatch(/^#[0-9a-f]{6}$/);
    expect(labelColor('Health')).toBe(labelColor('health'));
  });

  it('marks the words it read, each with its kind', () => {
    const text = 'Pay rent !h fri';
    const runs = splitMarks(text, tokenMarks(text, parse(text).tokens)).map((r) => ({ text: r.text, kind: r.mark?.kind ?? null }));
    expect(runs).toEqual([
      { text: 'Pay rent ', kind: null },
      { text: '!h', kind: 'priority' },
      { text: ' ', kind: null },
      { text: 'fri', kind: 'day' },
    ]);
  });

  it('keeps a lone weekday as the title', () => {
    expect(parse('Friday').title).toBe('Friday');
    expect(parse('Friday').doOn).toBeNull();
  });
});
