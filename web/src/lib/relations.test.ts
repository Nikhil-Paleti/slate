import { describe, expect, it } from 'vitest';
import type { Role, TaskLink } from './links';
import { blockedText, blockersOf, relatedCount, relatedProgress, relatedText, waitingText } from './relations';
import { blank, type Task } from './types';

const to = (role: Role, fields: Partial<Task>): TaskLink => ({ role, other: { ...blank('task', fields.title ?? 't'), ...fields }, links: [] });
const related = (...statuses: Task['status'][]) => statuses.map((status) => to('relates', { status }));

describe('relations', () => {
  it('counts related tasks and notes', () => {
    const text = (...statuses: Task['status'][]) => relatedText(related(...statuses));
    expect(text('todo')).toBe('Related to 1 task');
    expect(text('done')).toBe('Related to 1 task, done');
    expect(text('todo', 'done', 'backlog')).toBe('Related to 3 tasks, 1 done');
    expect(text('done', 'done', 'canceled')).toBe('Related to 2 tasks, all done');
    expect(text('todo', null)).toBe('Related to 1 task and 1 note');
    expect(text('todo', 'done', null, null)).toBe('Related to 2 tasks, 1 done, and 2 notes');
    expect(text(null)).toBe('Related to 1 note');
    expect(text('canceled')).toBe('Related to 1 canceled task');
    expect(relatedProgress(related(null, 'canceled'))).toBeNull();
    // A row counts them only from two up.
    expect(relatedCount(related('done', null))).toBeNull();
    expect(relatedCount(related('done', 'todo'))).toEqual({ done: 1, total: 2 });
    // What blocks it isn't counted as related.
    expect(relatedProgress([...related('done', 'todo'), to('blocks', { status: 'todo' })])).toEqual({ done: 1, total: 2 });
  });

  it('names what is in the way, while it is', () => {
    const blockers = (...links: TaskLink[]) => blockedText(blockersOf(links));
    const drill = to('blocked_by', { title: 'Get the drill', status: 'todo' });
    expect(blockers(drill)).toBe('Blocked by Get the drill');
    expect(blockers(drill, to('blocked_by', { title: 'Buy screws', status: 'in_progress' }))).toBe('Blocked by Get the drill and 1 more');
    for (const gone of [{ status: 'done' }, { status: 'canceled' }, { status: null }, { status: 'todo', archived_at: 5 }] as Partial<Task>[]) {
      expect(blockers(to('blocked_by', { title: 'Old', ...gone }))).toBeNull();
    }
    expect(blockers(to('blocks', { status: 'todo' }), to('relates', { status: 'todo' }))).toBeNull();
  });

  it('counts what is in the way and what waits, while they are open', () => {
    const [by, on, done] = [to('blocked_by', { status: 'todo' }), to('blocks', { status: 'todo' }), to('blocks', { status: 'done' })];
    expect(waitingText([by, by, on, done])).toBe('Blocked by 2, blocks 1');
    expect(waitingText([on])).toBe('Blocks 1');
    expect(waitingText([done, ...related('todo')])).toBeNull();
  });
});
