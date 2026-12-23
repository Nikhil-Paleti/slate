import { splitMarks } from 'mica';
import { describe, expect, it } from 'vitest';
import { MemoryStore } from './persist';
import { createTask, parseQuickAdd, readClock, tokenMarks } from './quickadd';
import { Replica } from './replica.svelte';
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

  it('reads a repeat as a habit schedule', () => {
    expect(parse('Floss daily').repeat).toEqual({ every: 'day' });
    expect(parse('Stretch every day').repeat).toEqual({ every: 'day' });
    expect(parse('Standup notes every weekday').repeat).toEqual({ days: [1, 2, 3, 4, 5] });
    const p = parse('Run every mon, wed fri');
    expect([p.title, p.repeat]).toEqual(['Run', { days: [1, 3, 5] }]);
    expect(parse('Gym every sun').repeat).toEqual({ days: [7] });
    expect(parse('Climb 3x a week').repeat).toEqual({ per_week: 3 });
    expect(parse('Climb 2 times a week').repeat).toEqual({ per_week: 2 });
    expect(parse('Buy 3 apples').repeat).toBeNull();
    expect(parse('every day counts').repeat).toBeNull();
    expect(parse('Read every').repeat).toBeNull();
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

  it('leaves days and ! words in a note\'s title', () => {
    const p = parseQuickAdd('Call notes fri !high #errand @home', { labels, topics, today: SUN, note: true });
    expect(p.title).toBe('Call notes fri !high');
    expect([p.doOn, p.priority]).toEqual([null, null]);
    expect(p.labels.map((l) => l.id)).toEqual(['e']);
    expect(p.topic?.id).toBe('h');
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

describe('createTask', () => {
  it('makes new labels, then the task', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const p = parse('Book dentist 45m !h #errand #health tomorrow @home due fri');
    const id = createTask(r, p, { status: 'todo', notes: ' Call first ', priority: null })!;
    const task = r.tasks.get(id)!;
    expect(task).toMatchObject({ title: 'Book dentist', priority: 2, estimate: 45, do_on: '2026-12-07', due: '2026-12-11', topic_id: 'h', description: 'Call first' });
    const made = r.labels.get(task.labels[1]!)!;
    expect(task.labels[0]).toBe('e');
    expect(made).toMatchObject({ name: 'health' });
    expect(made.color).toMatch(/^#[0-9a-f]{6}$/);
    expect(createTask(r, parse('!high #errand'), { status: 'todo', notes: '' })).toBeNull();

    // On a space's page: a loose task goes under the space, one in a topic takes the topic's.
    const loose = createTask(r, parse('Read the book'), { status: 'todo', notes: '', spaceId: 'k' })!;
    expect(r.tasks.get(loose)!.space_id).toBe('k');
    const inTopic = createTask(r, parse('Fix the sink @home'), { status: 'todo', notes: '', spaceId: 'k' })!;
    expect(r.tasks.get(inTopic)).toMatchObject({ topic_id: 'h', space_id: null });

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
