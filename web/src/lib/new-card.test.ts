// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Api } from './api';
import { canvasId, cardsOn, place } from './canvas';
import { linksOf } from './links';
import { NewCard, openNewCard } from './new-card.svelte';
import { MemoryStore } from './persist';
import { Screen } from './screen.svelte';
import { Session } from './session.svelte';
import { fakeServer } from './test/fake-server';
import { lastToast } from './test/toast';
import type { AddTo } from './ui.svelte';
import { Ui } from './ui.svelte';
import { daysBetween } from './view';

/** A Sunday, so "fri" is the 11th. */
const FRI = '2026-12-11';

async function setup() {
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', fakeServer().fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const r = session.replica;
  r.edit('label', 'errand', { name: 'errand', color: '#0b7f8f' });
  r.edit('space', 'house', { name: 'House', state: 'active', position: 'a' });
  r.edit('topic', 'home', { name: 'Home', status: 'active', space_id: 'house', position: 'a' });
  r.edit('topic', 'shed', { name: 'Shed', status: 'done', archived_at: 5, position: 'b' });
  const ui = new Ui(localStorage);
  const screen = new Screen(session, ui);
  screen.now = new Date(2026, 11, 6, 9);
  /** A new card's page, open. */
  const add = (from: AddTo | null = null, text = '') => {
    openNewCard(screen, text, from);
    return screen.newCard!;
  };
  const tasks = () => [...r.tasks.values()].filter((t) => !t.deleted);
  return { r, ui, screen, add, tasks };
}

beforeEach(() => void vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] }));
afterEach(() => void vi.useRealTimers());

const pause = () => vi.advanceTimersByTime(500);

describe('a new card', () => {
  it('is made once something is typed, not before', async () => {
    const { r, ui, add, tasks } = await setup();
    const was = r.outbox.length;
    const card = add();
    expect(ui.open).toBe(card.id);
    expect([card.made, card.kind, card.task.title]).toEqual([false, 'note', '']);
    card.type('Felt or');
    expect(card.made).toBe(false);
    pause();
    expect(card.task).toMatchObject({ title: 'Felt or', status: null });
    expect(card.task.short_id).toBeTruthy();
    card.type('Felt or metal');
    pause();
    expect(tasks().map((t) => t.title)).toEqual(['Felt or metal']);
    expect(r.outbox.length).toBeGreaterThan(was);
  });

  it('leaves nothing behind when it stays empty', async () => {
    const { r, add, tasks } = await setup();
    const was = r.outbox.length;
    add().leave();
    add().type('   ');
    pause();
    add();
    expect(r.outbox.length).toBe(was);
    // A day alone, or a title that was taken out again, is nothing to keep either.
    const card = add();
    r.edit('task', card.id, { do_on: FRI });
    card.type('Hm');
    pause();
    card.type('');
    card.leave();
    expect(tasks()).toEqual([]);
  });

  it('fills in the fields as the title says them, and takes them back', async () => {
    const { r, add } = await setup();
    const card = add();
    card.type('Renew car registration 45m fri !high #errand @home');
    pause();
    expect(card.task).toMatchObject({
      title: 'Renew car registration',
      estimate: 45,
      do_on: FRI,
      priority: 2,
      labels: ['errand'],
      topic_id: 'home',
      status: 'todo',
    });
    expect(card.kind).toBe('task');
    // The words stay in the box while he types, colored.
    expect(card.title).toBe('Renew car registration 45m fri !high #errand @home');
    expect(card.marks.length).toBe(5);

    card.type('Renew car registration 45m');
    pause();
    expect(card.task).toMatchObject({ estimate: 45, do_on: null, priority: 0, labels: [], topic_id: null, status: null });

    card.type('Renew car registration 45m fri');
    card.settle();
    expect([card.title, card.marks]).toEqual(['Renew car registration', []]);
    expect(card.task).toMatchObject({ estimate: 45, do_on: FRI, status: 'todo' });
    // Back in the title, what it said before stays.
    card.type('Renew the car registration 10:30');
    card.settle();
    expect(card.task).toMatchObject({ title: 'Renew the car registration', estimate: 45, do_on: FRI, do_at: '10:30' });
    expect([...r.labels.values()].length).toBe(1);
  });

  it('fills in the first and last day from the title, and takes the last back with it', async () => {
    const { add } = await setup();
    const card = add();
    card.type('Paint the shed 6h wed-fri');
    pause();
    const { do_on, do_until } = card.task;
    expect(daysBetween(do_on!, do_until!)).toBe(2);
    expect(card.task).toMatchObject({ title: 'Paint the shed', estimate: 360, status: 'todo' });
    expect(card.marks.length).toBe(2);
    card.type('Paint the shed 6h wed');
    card.settle();
    expect(card.task).toMatchObject({ do_on, do_until: null });
  });

  it('makes a new label only once the title is done', async () => {
    const { r, add } = await setup();
    const card = add();
    card.type('Renew passport #pap');
    pause();
    expect(r.labels.size).toBe(1);
    card.type('Renew passport #paperwork');
    card.settle();
    const made = [...r.labels.values()].find((l) => l.name === 'paperwork')!;
    expect(card.task.labels).toEqual([made.id]);
    expect(r.labels.size).toBe(2);
  });

  it('is a task once an estimate and a day are picked', async () => {
    const { r, add } = await setup();
    const card = add();
    r.edit('task', card.id, { estimate: 30 });
    card.planned();
    expect(card.kind).toBe('note');
    expect(card.hint).toContain('Pick a day too');
    r.edit('task', card.id, { do_on: FRI });
    card.planned();
    expect(card.task.status).toBe('todo');
    expect(card.hint).toBe('');
  });

  it("starts with a board column's status or priority", async () => {
    const { add } = await setup();
    const doing = add({ status: 'in_progress' });
    doing.type('Fix the gate');
    pause();
    expect(doing.task.status).toBeNull();
    doing.type('Fix the gate 1h today');
    pause();
    expect(doing.task.status).toBe('in_progress');
    expect(add({ priority: 1 }).task.priority).toBe(1);
    const done = add({ status: 'done' }, 'Paid the plumber');
    done.settle();
    expect(done.task).toMatchObject({ status: 'done', estimate: null });
  });

  it('goes in the topic or the space whose page shows', async () => {
    const { ui, add } = await setup();
    ui.showTopic('home');
    expect(add().task).toMatchObject({ topic_id: 'home', space_id: null });
    ui.showSpace('house');
    const card = add();
    expect(card.task).toMatchObject({ topic_id: null, space_id: 'house' });
    card.type('Paint @home');
    card.settle();
    expect(card.task).toMatchObject({ topic_id: 'home', space_id: null });
  });

  it('says what it made on leaving, and Undo takes it back', async () => {
    const { ui, add, tasks } = await setup();
    ui.showInbox();
    const card = add(null, 'Water the plants 15m today');
    ui.show(null);
    card.leave();
    expect(lastToast()?.text).toBe('Added “Water the plants”');
    expect(ui.selected).toBe(card.id);
    lastToast()!.undo!();
    expect(tasks()).toEqual([]);

    ui.setFilters('inbox', { priority: ['1'] });
    add(null, 'Pay the plumber 15m today').leave();
    expect(lastToast()?.text).toBe('Added “Pay the plumber”. The filters on this page hide it.');
    add(null, 'Frost dates').leave();
    expect(lastToast()?.text).toMatch(/^Saved as a note: “Frost dates”/);
  });

  it('reopens a closed topic for a task, not for a note', async () => {
    const { r, add } = await setup();
    const note = add(null, 'Roofing choices @shed');
    note.settle();
    expect(note.hint).toBe('Shed is closed, and stays closed for a note.');
    note.leave();
    expect(r.topics.get('shed')!.archived_at).toBe(5);
    const task = add(null, 'Order the timber 45m fri @shed');
    task.settle();
    expect(task.hint).toBe('Shed is closed: this reopens it.');
    task.leave();
    expect(r.topics.get('shed')).toMatchObject({ status: 'active', archived_at: null });
    expect(lastToast()?.text).toBe('Added “Order the timber” and reopened Shed');
    lastToast()!.undo!();
    expect(r.topics.get('shed')).toMatchObject({ status: 'done', archived_at: 5 });
  });

  it('repeats when its title says so, and is a task once it has an estimate', async () => {
    const { r, add } = await setup();
    const card = add(null, 'Stretch every weekday');
    pause();
    const rule = { every: 'week', days: [1, 2, 3, 4, 5] };
    const day = card.task.do_on!;
    expect(day).toBeTruthy();
    expect(card.task).toMatchObject({ title: 'Stretch', status: null, repeats: rule, repeat_day: day });
    // Taken out of the title before he leaves it, it's gone again.
    card.type('Stretch');
    pause();
    expect(card.task).toMatchObject({ title: 'Stretch', repeats: null, repeat_day: null, do_on: null });
    card.type('Stretch 15m every weekday');
    card.settle();
    expect(card.title).toBe('Stretch');
    expect(card.task).toMatchObject({ status: 'todo', estimate: 15, repeats: rule, repeat_day: day, do_on: day });
    card.leave();
    expect(lastToast()?.text).toBe('Added “Stretch”');
    expect(r.habits.size).toBe(0);
  });

  it('goes beside a canvas card, linked, and Undo takes that back too', async () => {
    const { r, add } = await setup();
    const home = { kind: 'topic', id: 'home' } as const;
    r.edit('task', 'a', { title: 'Read the docs', topic_id: 'home' });
    place(r, home, 'a');
    const on = () => cardsOn(r, canvasId('home')).map((c) => c.task.id);
    const linked = () => linksOf(r.links.values(), r.tasks, 'a').map((l) => l.other.id);
    add({ beside: { home, id: 'a' } }).leave();
    expect([on(), linked()]).toEqual([['a'], []]);
    // Its link alone is nothing to keep.
    const empty = add({ beside: { home, id: 'a' } });
    r.edit('task', empty.id, { do_on: FRI });
    expect(linked()).toEqual([empty.id]);
    empty.leave();
    expect([on(), linked()]).toEqual([['a'], []]);
    const card = add({ beside: { home, id: 'a' } }, 'Swizzles');
    card.leave();
    expect(on()).toContain(card.id);
    expect(linked()).toEqual([card.id]);
    lastToast()!.undo!();
    expect([on(), linked()]).toEqual([['a'], []]);
  });

  it('takes the place of a new card that was open', async () => {
    const { ui, screen, add, tasks } = await setup();
    const first = add(null, 'One');
    const second = add();
    expect(tasks().map((t) => t.title)).toEqual(['One']);
    expect([ui.open, ui.depth, screen.newCard?.id]).toEqual([second.id, 1, second.id]);
    expect(first.id).not.toBe(second.id);
  });

  it('is made by the first thing added to it, like a checklist item', async () => {
    const { r, ui, add, tasks } = await setup();
    ui.showTopic('home');
    const card = add();
    r.create('checkitem', { task_id: card.id, text: 'Milk', position: 'a' });
    expect(card.task).toMatchObject({ topic_id: 'home' });
    expect(card.made).toBe(true);
    card.leave();
    expect(tasks().map((t) => t.id)).toEqual([card.id]);
  });
});

it('is not made by an edit elsewhere', async () => {
  const { r, screen } = await setup();
  const card = new NewCard(screen);
  card.open();
  r.edit('task', 'x', { title: 'Other', parent_id: null });
  expect(card.made).toBe(false);
});
