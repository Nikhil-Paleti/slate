import { describe, expect, it } from 'vitest';
import { MemoryStore } from './persist';
import { answer, asksForPlan, changeStatus, dropCard, planning } from './planning.svelte';
import { Replica } from './replica.svelte';
import type { Screen } from './screen.svelte';
import { blank, type Task } from './types';
import type { Column } from './view';

const task = (f: Partial<Task>): Task => ({ ...blank('task', 't'), status: 'todo', ...f });
const plan = { estimate: 30, do_on: '2026-12-06' };

describe('changing a status', () => {
  it('asks a note for a plan with any open status, and a task only for Todo and In progress', () => {
    const note = task({ status: null });
    for (const s of ['backlog', 'todo', 'in_progress'] as const) expect(asksForPlan(note, s)).toBe(true);
    for (const s of ['done', 'canceled', null] as const) expect(asksForPlan(note, s)).toBe(false);
    expect(asksForPlan(task({ status: null, ...plan }), 'todo')).toBe(false);

    const old = task({ status: 'done' });
    expect(['backlog', 'todo', 'in_progress'].map((s) => asksForPlan(old, s as Task['status']))).toEqual([false, true, true]);
    expect(asksForPlan(task({ status: 'done', ...plan }), 'todo')).toBe(false);
    expect(asksForPlan(task({ status: 'done', parent_id: 'p' }), 'todo')).toBe(false);
  });

  it('makes the caller’s own change once it has a plan, and takes it all back at once', () => {
    const replica = new Replica(new MemoryStore(), 'web-test0001');
    let undo: (() => void) | undefined;
    const screen = { session: { replica }, ui: { say: (_: string, u?: () => void) => (undo = u) } } as unknown as Screen;
    const id = replica.create('task', { title: 'Paint codes', status: null, position: 'a' });
    const now = () => replica.tasks.get(id)!;
    const drop = () => replica.edit('task', id, { status: 'todo', position: 'm' });

    expect(changeStatus(screen, now(), 'todo', drop)).toBe(false);
    expect(now()).toMatchObject({ status: null, position: 'a' });
    answer(screen, planning.asked!, plan.estimate, plan.do_on);
    planning.asked = null;
    expect(now()).toMatchObject({ status: 'todo', position: 'm', ...plan });
    undo!();
    expect(now()).toMatchObject({ status: null, position: 'a', estimate: null, do_on: null });
  });

  it('asks for a plan when a note is dropped among the tasks, and turns a task dropped among the notes into one', () => {
    const replica = new Replica(new MemoryStore(), 'web-test0001');
    let undo: (() => void) | undefined;
    const said: string[] = [];
    const screen = { session: { replica }, ui: { say: (text: string, u?: () => void) => (said.push(text), (undo = u)) } } as unknown as Screen;
    const add = (id: string, f: Partial<Task>) => replica.edit('task', id, { title: id, status: 'todo', ...f });
    add('note', { status: null, position: 'b' });
    add('one', { position: 'c', ...plan });
    add('parent', { position: 'd' });
    add('kid', { position: 'e', parent_id: 'parent' });
    const get = (id: string) => replica.tasks.get(id)!;
    const notes: Column = { key: 'notes', name: 'Notes', note: true, tasks: [get('note')] };
    const urgent: Column = { key: '1', name: 'Urgent', priority: 1, tasks: [] };

    dropCard(screen, urgent, get('note'), 0);
    expect(planning.asked).toMatchObject({ id: 'note', status: 'todo' });
    expect(get('note')).toMatchObject({ status: null, priority: 0 });
    answer(screen, planning.asked!, plan.estimate, plan.do_on);
    planning.asked = null;
    expect(get('note')).toMatchObject({ status: 'todo', priority: 1, ...plan });

    dropCard(screen, notes, get('one'), 0);
    expect(get('one').status).toBeNull();
    undo!();
    expect(get('one')).toMatchObject({ status: 'todo', position: 'c' });

    dropCard(screen, notes, get('parent'), 0);
    expect(get('parent').status).toBe('todo');
    expect(said.at(-1)).toContain('subtasks');
  });
});
