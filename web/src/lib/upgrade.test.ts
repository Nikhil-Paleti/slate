import { describe, expect, it } from 'vitest';
import { format } from './hlc';
import { upgradeOutbox, type OldItem, type OldRow } from './upgrade';

const T0 = 1_796_500_000_000;
const at = (s: number) => format({ ms: T0 + s * 1000, counter: 0, node: 'web-abcd1234-wxyz' });

/** Waiting changes a second apart, each `[entity, id, field, value, prev clock]`; no fifth means the field is new. */
function waiting(...items: [string, string, string, unknown, (string | null)?, unknown?][]): OldItem[] {
  return items.map(([entity, id, field, value, prevHlc = null, prevValue = null], k) => ({
    n: 1000 + k * 10,
    entity,
    id,
    field,
    value,
    hlc: at(k),
    prev: { value: prevValue, hlc: prevHlc },
  }));
}

const row = (key: string, fields: object, clocked: string[] = Object.keys(fields)): OldRow => ({
  key,
  row: { id: key.split('/')[1], ...fields },
  hlc: Object.fromEntries(clocked.map((f) => [f, 'before'])),
});

/** What goes out: `entity/id/field`, the value and which second's clock it carries. */
const out = (items: OldItem[], rows: OldRow[] = [], now = T0) =>
  upgradeOutbox(items, rows, now).map((i) => [`${i.entity}/${i.id}/${i.field}`, i.value, [0, 1, 2, 3, 4, 5, 6, 7].findIndex((s) => at(s) === i.hlc)]);

describe('waiting changes at the move to spaces and topics', () => {
  it('get the new names, and keep their order, clocks and what was there before', () => {
    const items = waiting(
      ['interest', 'home', 'name', 'Home'],
      ['project', 'shed', 'name', 'Shed'],
      ['project', 'shed', 'interest_id', 'home'],
      ['task', 't', 'project_id', 'shed', 'before', 'barn'],
      ['task', 't', 'interest_id', 'home', 'before'],
      ['areaitem', 'area_1', 'interest_id', 'home'],
      ['areaitem', 'area_1', 'project_id', 'shed'],
      ['setting', 'me', 'area_view', 'tasks'],
    );
    expect(out(items)).toEqual([
      ['space/home/name', 'Home', 0],
      ['topic/shed/name', 'Shed', 1],
      ['topic/shed/space_id', 'home', 2],
      ['task/t/topic_id', 'shed', 3],
      ['task/t/space_id', 'home', 4],
      ['spaceitem/area_1/space_id', 'home', 5],
      ['spaceitem/area_1/topic_id', 'shed', 6],
      ['setting/me/space_view', 'tasks', 7],
    ]);
    const moved = upgradeOutbox(items, [], T0);
    expect(moved[3]!.prev).toEqual({ value: 'barn', hlc: 'before' });
    expect(moved.map((i) => i.n)).toEqual([1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007]);
    expect(upgradeOutbox([], [], T0)).toEqual([]);
  });

  it('leave the old spaces, budgets and hours behind, and never mix the two meanings of a space', () => {
    const items = waiting(
      ['space', 'per', 'name', 'Personal'],
      ['space', 'per', 'weekly_min', 900],
      ['task', 't', 'space_id', 'per'],
      ['task', 't', 'interest_id', 'home', 'before'],
      ['label', 'l', 'space_id', 'per'],
      ['habit', 'h', 'space_id', 'per'],
      ['habit', 'h', 'minutes', 20],
      ['interest', 'home', 'budget', { per: 60 }],
    );
    expect(out(items)).toEqual([['task/t/space_id', 'home', 3]]);
  });
});

describe('a waiting note', () => {
  it('made offline has no status', () => {
    const items = waiting(['task', 'n', 'title', 'A link'], ['task', 'n', 'kind', 'note'], ['task', 'n', 'status', 'todo']);
    expect(out(items)).toEqual([
      ['task/n/title', 'A link', 0],
      ['task/n/status', null, 1],
    ]);
  });

  it('that was a task loses its status by the clock of the switch', () => {
    const items = waiting(['task', 't', 'status', 'in_progress', 'before'], ['task', 't', 'kind', 'note', 'before']);
    expect(out(items, [row('task/t', { kind: 'note', status: 'in_progress' })])).toEqual([['task/t/status', null, 1]]);
  });

  it('that becomes a task gets the status it showed, by the newest of the two clocks', () => {
    const note = row('task/n', { kind: 'task', status: 'backlog' });
    expect(out(waiting(['task', 'n', 'kind', 'task', 'before']), [note])).toEqual([['task/n/status', 'backlog', 0]]);
    const both = waiting(['task', 'n', 'kind', 'task', 'before'], ['task', 'n', 'status', 'in_progress', 'before']);
    expect(out(both, [note])).toEqual([['task/n/status', 'in_progress', 1]]);
  });

  it('switched back and forth ends as it was left', () => {
    const items = waiting(['task', 'n', 'kind', 'task', 'before'], ['task', 'n', 'kind', 'note', 'before']);
    expect(out(items, [row('task/n', { kind: 'note', status: 'todo' })])).toEqual([['task/n/status', null, 1]]);
  });

  it('ticked off is archived, and ticked open again is not', () => {
    const note = row('task/n', { kind: 'note', status: 'done' });
    expect(out(waiting(['task', 'n', 'status', 'done', 'before', 'todo']), [note])).toEqual([['task/n/archived_at', T0, 0]]);
    expect(out(waiting(['task', 'n', 'status', 'todo', 'before', 'done']), [note])).toEqual([['task/n/archived_at', null, 0]]);
    expect(out(waiting(['task', 'n', 'status', 'todo', 'before', 'backlog']), [note])).toEqual([]);
    const made = waiting(['task', 'n', 'kind', 'note'], ['task', 'n', 'status', 'done']);
    expect(out(made)).toEqual([
      ['task/n/status', null, 0],
      ['task/n/archived_at', T0 + 1000, 1],
    ]);
  });

  it('that was done when it became one is archived', () => {
    const items = waiting(['task', 'n', 'kind', 'note', 'before', 'task']);
    expect(out(items, [row('task/n', { kind: 'note', status: 'done' })])).toEqual([
      ['task/n/archived_at', T0, 0],
      ['task/n/status', null, 0],
    ]);
  });

  it('ticked off before the upgrade and made a task here comes out of the archive', () => {
    const items = waiting(['task', 'n', 'kind', 'task', 'before', 'note']);
    expect(out(items, [row('task/n', { kind: 'task', status: 'done' })])).toEqual([
      ['task/n/archived_at', null, 0],
      ['task/n/status', 'done', 0],
    ]);
    const reopened = waiting(['task', 'n', 'status', 'todo', 'before', 'done'], ['task', 'n', 'kind', 'task', 'before', 'note']);
    expect(out(reopened, [row('task/n', { kind: 'task', status: 'todo' })])).toEqual([
      ['task/n/archived_at', null, 1],
      ['task/n/status', 'todo', 1],
    ]);
  });

  it('he archived himself keeps the day he did', () => {
    const items = waiting(['task', 'n', 'kind', 'task', 'before', 'note']);
    expect(out(items, [row('task/n', { kind: 'task', status: 'done', archived_at: 5 })])).toEqual([['task/n/status', 'done', 0]]);
  });
});

describe('a waiting task', () => {
  it('keeps its own status changes', () => {
    const items = waiting(['task', 't', 'status', 'done', 'before', 'todo'], ['task', 't', 'title', 'Fixed', 'before']);
    expect(out(items, [row('task/t', { kind: 'task', status: 'done' })])).toEqual([
      ['task/t/status', 'done', 0],
      ['task/t/title', 'Fixed', 1],
    ]);
    expect(upgradeOutbox(items, [], T0)[0]!.prev).toEqual({ value: 'todo', hlc: 'before' });
  });

  it('made offline with no word on its status is one to do, not a note', () => {
    const items = waiting(['task', 't', 'title', 'Buy milk']);
    const said = [
      ['task/t/status', 'todo', 0],
      ['task/t/title', 'Buy milk', 0],
    ];
    expect(out(items)).toEqual(said);
    expect(out(items, [row('task/t', { title: 'Buy milk', status: 'todo', kind: 'task' }, ['title'])])).toEqual(said);
    // One the server knows only has a new title.
    expect(out(waiting(['task', 't', 'title', 'Buy oats', 'before']))).toEqual([['task/t/title', 'Buy oats', 0]]);
  });
});

describe('waiting time', () => {
  it('of a timer started offline ends at the upgrade, its end first', () => {
    const items = waiting(['timeentry', 'e', 'task_id', 't'], ['timeentry', 'e', 'started_at', T0]);
    expect(out(items, [], T0 + 60_000)).toEqual([
      ['timeentry/e/task_id', 't', 0],
      ['timeentry/e/ended_at', T0 + 60_000, 1],
      ['timeentry/e/started_at', T0, 1],
    ]);
  });

  it('with an end, or known to the server, is as it was', () => {
    const ended = waiting(['timeentry', 'e', 'started_at', T0], ['timeentry', 'e', 'ended_at', T0 + 5]);
    expect(out(ended)).toHaveLength(2);
    expect(out(waiting(['timeentry', 'e', 'started_at', T0, 'before']))).toEqual([['timeentry/e/started_at', T0, 0]]);
    expect(out(waiting(['timeentry', 'e', 'ended_at', T0 + 5, 'before']))).toEqual([['timeentry/e/ended_at', T0 + 5, 0]]);
  });
});
