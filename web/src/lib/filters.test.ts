import { describe, expect, it } from 'vitest';
import { filterOptions, filtering, fits, knownFilters, toggled, withPicked, type FilterRows, type Filters } from './filters';
import { blank, type Space, type Label, type Topic, type Task } from './types';

const NOW = new Date(2026, 11, 6, 12, 0); // Sun Dec 6, 2026, local time

const task = (id: string, fields: Partial<Task> = {}): Task => ({ ...blank('task', id), title: id, status: 'todo', ...fields });
const byId = <T extends { id: string }>(rows: T[]) => new Map(rows.map((r) => [r.id, r]));

/** Home and Garden, a shed in both, a bed in Garden alone. */
function rows(tasks: Task[]): FilterRows {
  const space = (id: string, name: string): Space => ({ ...blank('space', id), name, state: 'active' });
  const topic = (id: string, name: string, space_id: string | null): Topic => ({ ...blank('topic', id), name, space_id });
  const label = (id: string, name: string): Label => ({ ...blank('label', id), name });
  return {
    tasks: byId(tasks),
    labels: byId([label('errand', 'Errand'), label('plan', 'Plan'), { ...label('gone', 'Gone'), deleted: true }]),
    spaces: byId([space('home', 'Home'), space('garden', 'Garden')]),
    topics: byId([topic('shed', 'Tool shed', 'home'), topic('bed', 'Raised beds', 'garden')]),
    moreSpaces: new Map([['shed', ['garden']]]),
  };
}

const shown = (tasks: Task[], filters: Filters) => {
  const r = rows(tasks);
  return tasks.filter((t) => fits(t, filters, r, NOW)).map((t) => t.id);
};

describe('filters', () => {
  it('lets everything through with nothing picked', () => {
    expect(shown([task('a'), task('b', { status: 'done' })], {})).toEqual(['a', 'b']);
    expect(shown([task('a')], { status: [] })).toEqual(['a']);
    expect(filtering({})).toBe(false);
    expect(filtering({ due: ['late'] }, ['label'])).toBe(false);
    expect(filtering({ due: ['late'] })).toBe(true);
  });

  it('adds up values of one kind and narrows by each kind', () => {
    const tasks = [task('a', { priority: 1 }), task('b', { priority: 2, status: 'in_progress' }), task('c', { priority: 3, status: 'in_progress' })];
    expect(shown(tasks, { priority: ['1', '2'] })).toEqual(['a', 'b']);
    expect(shown(tasks, { priority: ['1', '2'], status: ['in_progress'] })).toEqual(['b']);
  });

  it('reads due dates by today, and calls only open work overdue', () => {
    const tasks = [
      task('late', { due: '2026-12-01' }),
      task('was', { due: '2026-12-01', status: 'done' }),
      task('now', { due: '2026-12-06' }),
      task('last', { due: '2026-12-13' }),
      task('far', { due: '2026-12-14' }),
      task('never'),
    ];
    expect(shown(tasks, { due: ['late'] })).toEqual(['late']);
    expect(shown(tasks, { due: ['today'] })).toEqual(['now']);
    expect(shown(tasks, { due: ['week'] })).toEqual(['now', 'last']);
    expect(shown(tasks, { due: ['none'] })).toEqual(['never']);
    expect(shown(tasks, { due: ['late', 'week'] })).toEqual(['late', 'now', 'last']);
  });

  it('reads the day it is planned for, and finds what needs a plan', () => {
    const plan = { estimate: 30 };
    const tasks = [
      task('late', { do_on: '2026-12-01', ...plan }),
      task('did', { do_on: '2026-12-01', status: 'done', ...plan }),
      task('now', { do_on: '2026-12-06', ...plan }),
      task('soon', { do_on: '2026-12-13' }),
      task('far', { do_on: '2026-12-14', ...plan }),
      task('bare'),
      task('note', { status: null, do_on: '2026-12-06' }),
    ];
    expect(shown(tasks, { day: ['late'] })).toEqual(['late']);
    expect(shown(tasks, { day: ['today'] })).toEqual(['now']);
    expect(shown(tasks, { day: ['week'] })).toEqual(['now', 'soon']);
    expect(shown(tasks, { day: ['unplanned'] })).toEqual(['soon', 'bare']);
  });

  it('finds a task that takes several days by any of them, and as late only after the last', () => {
    const tasks = [
      task('over', { do_on: '2026-12-01', do_until: '2026-12-05' }),
      task('on', { do_on: '2026-12-01', do_until: '2026-12-06' }),
      task('soon', { do_on: '2026-12-13', do_until: '2026-12-20' }),
    ];
    expect(shown(tasks, { day: ['late'] })).toEqual(['over']);
    expect(shown(tasks, { day: ['today'] })).toEqual(['on']);
    expect(shown(tasks, { day: ['week'] })).toEqual(['on', 'soon']);
  });

  it('finds work by label, a deleted one counting as none', () => {
    const tasks = [task('a', { labels: ['errand', 'plan'] }), task('b', { labels: ['gone'] }), task('c')];
    expect(shown(tasks, { label: ['plan'] })).toEqual(['a']);
    expect(shown(tasks, { label: ['none'] })).toEqual(['b', 'c']);
  });

  it("finds a shared topic's work in each of its spaces", () => {
    const tasks = [task('shed', { topic_id: 'shed' }), task('bed', { topic_id: 'bed' }), task('home', { space_id: 'home' }), task('loose')];
    expect(shown(tasks, { space: ['home'] })).toEqual(['shed', 'home']);
    expect(shown(tasks, { space: ['garden'] })).toEqual(['shed', 'bed']);
    expect(shown(tasks, { space: ['none'] })).toEqual(['loose']);
    expect(shown(tasks, { topic: ['bed', 'none'] })).toEqual(['bed', 'home', 'loose']);
  });

  it('finds what repeats, by how often, and offers that once something does', () => {
    const tasks = [
      task('trash', { repeats: { every: 'week', days: [2] } }),
      task('bills', { repeats: { every: 'month', day: 1 } }),
      task('was', { repeats: { every: 'week', days: [1] }, status: 'done' }),
      task('note', { repeats: { every: 'week', days: [1] }, status: null }),
      task('once'),
    ];
    expect(shown(tasks, { repeats: ['any'] })).toEqual(['trash', 'bills']);
    expect(shown(tasks, { repeats: ['month', 'year'] })).toEqual(['bills']);
    const options = (over: Task[], filters: Filters = {}) => filterOptions('repeats', over, filters, rows(over), NOW).map((o) => `${o.name} ${o.count}`);
    expect(options(tasks)).toEqual(['All repeating 2', 'Weekly 1', 'Monthly 1', 'Yearly 0']);
    expect(options(tasks.slice(2))).toEqual([]);
    expect(options([], { repeats: ['any'] })).toHaveLength(4);
  });

  it('puts a value in, takes it out, and drops a kind left empty', () => {
    expect(toggled({}, 'status', 'todo')).toEqual({ status: ['todo'] });
    expect(toggled({ status: ['todo'], due: ['late'] }, 'status', 'todo')).toEqual({ due: ['late'] });
    expect(withPicked({ status: ['todo'] }, 'status', [])).toEqual({});
  });
});

describe('filter options', () => {
  const tasks = [
    task('a', { status: 'todo', priority: 1, labels: ['plan'], topic_id: 'shed' }),
    task('b', { status: 'todo', priority: 2 }),
    task('c', { status: 'in_progress', priority: 1, labels: ['errand', 'gone'], space_id: 'home' }),
  ];
  const options = (kind: Parameters<typeof filterOptions>[0], filters: Filters = {}) =>
    filterOptions(kind, tasks, filters, rows(tasks), NOW).map((o) => `${o.picked ? '*' : ''}${o.name} ${o.count}`);

  it('counts what each value would show beside the other kinds', () => {
    expect(options('priority')).toEqual(['Urgent 2', 'High 1', 'Medium 0', 'Low 0', 'No priority 0']);
    expect(options('priority', { status: ['todo'], priority: ['2'] })).toEqual(['Urgent 1', '*High 1', 'Medium 0', 'Low 0', 'No priority 0']);
  });

  it('offers the labels, spaces and topics in use, by name', () => {
    expect(options('label')).toEqual(['Errand 1', 'Plan 1', 'No label 1']);
    expect(options('space')).toEqual(['Garden 1', 'Home 2', 'No space 1']);
    expect(options('topic')).toEqual(['Tool shed 1', 'No topic 2']);
  });

  it('keeps a picked one that nothing here has any more, so it can be taken out', () => {
    expect(options('topic', { topic: ['bed'] })).toEqual(['*Raised beds 0', 'Tool shed 1', 'No topic 2']);
  });

  it('offers no labels where none are in use', () => {
    const plain = [task('a')];
    expect(filterOptions('label', plain, {}, rows(plain), NOW)).toEqual([]);
  });
});

describe('saved filters', () => {
  it('keeps the kinds it knows and drops the rest', () => {
    expect(knownFilters({ status: ['todo', 3], color: ['red'], due: 'late', label: [] })).toEqual({ status: ['todo'] });
    expect(knownFilters(null)).toEqual({});
    expect(knownFilters('x')).toEqual({});
  });
});
