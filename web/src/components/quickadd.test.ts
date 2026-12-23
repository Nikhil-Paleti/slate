// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { isApple } from 'mica';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import CommandPalette from './CommandPalette.svelte';
import QuickAdd from './QuickAdd.svelte';
import { lastToast } from '../lib/test/toast';

async function setup(component: typeof QuickAdd | typeof CommandPalette, prep?: (ui: Ui) => void) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'label' | 'project', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('label', 'errand', { space_id: 'p', name: 'errand', color: '#0b7f8f' });
  put('project', 'home', { space_id: 'p', name: 'Home', position: 'a' });
  put('task', 'i1', { space_id: 'w', title: 'Profile the sweep', number: 41 });
  put('task', 'i2', { space_id: 'p', title: 'Renew passport', number: 3 });
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const ui = new Ui(localStorage);
  ui.space = 'p';
  prep?.(ui);
  const screen = new Screen(session, ui);
  // Dialogs render at the end of the body: start each test with an empty one.
  document.body.replaceChildren();
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(component, { target, props: { screen } });
  flushSync();
  return { session, screen, ui, target, comp };
}

/** The quick-add title: a mica TextField whose label is hidden. */
function titleField() {
  const label = [...document.querySelectorAll('label')].find((l) => l.textContent?.trim() === 'Title')!;
  return document.getElementById(label.htmlFor) as HTMLInputElement;
}

/** The estimate box, next to the due date. */
function estimateField() {
  const label = [...document.querySelectorAll('label')].find((l) => l.textContent?.trim() === 'Estimate')!;
  return document.getElementById(label.htmlFor) as HTMLInputElement;
}

function type(el: HTMLInputElement | HTMLTextAreaElement, value: string) {
  el.value = value;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

function key(el: Element, key: string, mods: KeyboardEventInit = {}) {
  el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...mods }));
  flushSync();
}

describe('quick-add', () => {
  it("starts in the topic being looked at, with a board column's status", async () => {
    const { target, session, ui, comp } = await setup(QuickAdd, (ui) => {
      ui.space = 'all';
      ui.showProject('home');
      ui.addTo = { status: 'in_progress' };
      ui.adding = '';
    });
    expect(ui.addTo).toBeNull();
    expect(document.querySelector('.crumb')?.textContent).toContain('Personal');
    expect(document.querySelector('.chips')?.textContent).toContain('In progress');
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Topic or area"]')?.value).toBe('Home');
    const title = titleField();
    type(title, 'Fix the gate');
    type(estimateField(), '1h 30m');
    key(title, 'Enter');
    const made = [...session.replica.tasks.values()].find((i) => i.title === 'Fix the gate')!;
    expect(made).toMatchObject({ space_id: 'p', project_id: 'home', status: 'in_progress', estimate: 90 });
    unmount(comp);
  });

  it('says so when the page’s filters hide the new task', async () => {
    const { ui, comp } = await setup(QuickAdd, (ui) => {
      ui.showInbox();
      ui.showSpace('p');
      ui.setFilters('inbox p', { priority: ['1'] });
      ui.adding = '';
    });
    const add = (text: string) => {
      type(titleField(), text);
      titleField().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', metaKey: true, bubbles: true }));
      flushSync();
    };
    add('Water the plants');
    expect(lastToast()?.text).toBe('Created “Water the plants”. The filters on this page hide it.');
    // Out of sight, it isn't the row the keys act on.
    expect(ui.selected).toBeNull();
    add('Pay the plumber !urgent');
    expect(lastToast()?.text).toBe('Created “Pay the plumber”');
    expect(ui.selected).not.toBeNull();
    unmount(comp);
  });

  it('colours what it read and creates the task in the space showing', async () => {
    const { target, session, ui, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    expect(document.querySelector('.crumb')?.textContent).toContain('Personal');
    expect(document.querySelector('.num')?.textContent).toBe('PER-4');

    const title = titleField();
    type(title, 'Renew car registration !high #errand #dmv fri @home');
    const kinds = [...document.querySelectorAll<HTMLElement>('.mica-text-field-mirror .mica-text-field-mark')].map((s) => s.dataset.kind);
    expect(kinds).toEqual(['priority', 'label', 'label', 'due', 'project']);
    expect(document.querySelector('.chips')?.textContent).toContain('High');
    expect(document.querySelector('.chips')?.textContent).toContain('+ dmv');
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Topic or area"]')?.value).toBe('Home');

    type(document.querySelector('textarea')!, 'Bring the old card');
    key(title, 'Enter');
    const made = [...session.replica.tasks.values()].find((i) => i.title === 'Renew car registration')!;
    expect(made).toMatchObject({ space_id: 'p', priority: 2, project_id: 'home', description: 'Bring the old card' });
    expect(made.labels).toHaveLength(2);
    expect(ui.adding).toBeNull();
    expect(lastToast()?.text).toBe('Created “Renew car registration”');
    lastToast()!.undo!();
    expect(session.replica.tasks.get(made.id)!.deleted).toBe(true);
    unmount(comp);
  });

  it('reopens a closed topic for a task, saying so first, and leaves it closed for a note', async () => {
    const { session, ui, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    const r = session.replica;
    r.edit('project', 'home', { status: 'done', archived_at: 5 });
    flushSync();
    const title = titleField();
    type(title, 'Fix the gate @home');
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Topic or area"]')?.value).toBe('Home');
    expect(document.querySelector('.hint')?.textContent).toContain('Home is closed: this reopens it');
    [...document.querySelectorAll<HTMLElement>('[role="radio"]')].find((b) => b.textContent?.trim() === 'Note')!.click();
    flushSync();
    expect(document.querySelector('.hint')?.textContent).toContain('stays closed for a note');
    key(title, 'Enter');
    expect(r.projects.get('home')!.status).toBe('done');
    ui.adding = '';
    unmount(comp);

    const again = mount(QuickAdd, { target: document.body, props: { screen: new Screen(session, ui) } });
    flushSync();
    type(titleField(), 'Paint the gate @home');
    key(titleField(), 'Enter');
    expect(r.projects.get('home')).toMatchObject({ status: 'active', archived_at: null });
    expect(lastToast()?.text).toBe('Created “Paint the gate” and reopened Home');
    lastToast()!.undo!();
    expect(r.projects.get('home')).toMatchObject({ status: 'done', archived_at: 5 });
    unmount(again);
  });

  it('means the open one when a closed one goes by the name too', async () => {
    const { session, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    const r = session.replica;
    r.edit('project', 'home', { archived_at: 5 });
    r.edit('project', 'hometown', { space_id: 'p', name: 'Hometown', status: 'active', position: 'z' });
    flushSync();
    type(titleField(), 'Book a train @homet');
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Topic or area"]')?.value).toBe('Hometown');
    type(titleField(), 'Book a train @home');
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Topic or area"]')?.value).toBe('Hometown');
    expect(document.querySelector('.hint')?.textContent).not.toContain('closed');
    unmount(comp);
  });

  it('plans the task for a time it reads, showing the day and time before creating it', async () => {
    const { target, session, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    const title = titleField();
    type(title, 'Call the dentist tomorrow 3pm');
    const kinds = [...document.querySelectorAll<HTMLElement>('.mica-text-field-mirror .mica-text-field-mark')].map((s) => s.dataset.kind);
    expect(kinds).toEqual(['due', 'at']);
    expect(document.querySelector('.chips')?.textContent).toMatch(/Do \w{3}, \w{3} \d+, 3:00 PM/);
    key(title, 'Enter');
    const made = [...session.replica.tasks.values()].find((i) => i.title === 'Call the dentist')!;
    expect(made.do_at).toBe('15:00');
    expect(made.do_on).not.toBeNull();
    expect(made.due).toBeNull();
    unmount(comp);
  });

  it('makes a habit when the line repeats, on that schedule', async () => {
    const { session, ui, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    const title = titleField();
    type(title, 'Stretch every mon wed');
    expect(document.querySelector('.crumb')?.textContent).toContain('New habit');
    expect(document.querySelector('.chips')?.textContent).toContain('Habit: Mon Wed');
    // A habit has no kind, status, priority, due date, estimate or project here.
    expect(document.querySelector('.chips')?.textContent).not.toContain('Backlog');
    expect(document.querySelector('.chips input[placeholder="Estimate"]')).toBeNull();
    expect(document.querySelector('.chips [aria-label="Kind"], .chips [role="radiogroup"]')).toBeNull();
    key(title, 'Enter');
    const made = [...session.replica.habits.values()].find((h) => h.name === 'Stretch')!;
    expect(made).toMatchObject({ space_id: 'p', schedule: { days: [1, 3] }, target: 1 });
    expect([...session.replica.tasks.values()].some((i) => i.title.startsWith('Stretch'))).toBe(false);
    expect(lastToast()?.text).toBe('Created habit “Stretch”');
    unmount(comp);
  });

  it('makes a note from New note, keeping its days and ! words in the title', async () => {
    const { session, ui, comp } = await setup(QuickAdd, (ui) => {
      ui.showProject('home');
      ui.newNote();
    });
    expect(ui.addingNote).toBe(false);
    expect(document.querySelector('.crumb')?.textContent).toContain('New note');
    const chips = document.querySelector('.chips')?.textContent ?? '';
    expect(chips).not.toContain('Todo');
    expect(chips).not.toContain('No priority');
    expect(document.querySelector('input[aria-label="Due date"]')).toBeNull();
    const title = titleField();
    type(title, 'Call notes fri !important #errand');
    key(title, 'Enter');
    const made = [...session.replica.tasks.values()].find((i) => i.title.startsWith('Call notes'))!;
    expect(made).toMatchObject({ kind: 'note', title: 'Call notes fri !important', project_id: 'home', priority: 0, due: null, status: 'todo' });
    expect(made.labels).toHaveLength(1);
    expect(lastToast()?.text).toBe('Created note “Call notes fri !important”');
    unmount(comp);
  });

  it('puts a task right in an area, named with @ or already showing', async () => {
    const { session, ui, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    const r = session.replica;
    const garden = r.create('interest', { name: 'Garden', state: 'active', deleted: false, position: 'a' });
    flushSync();
    const home = () => document.querySelector<HTMLInputElement>('input[aria-label="Topic or area"]')?.value;
    const made = (title: string) => [...r.tasks.values()].find((i) => i.title === title);
    type(titleField(), 'Order seeds @garden');
    expect(home()).toBe('Garden');
    expect(document.querySelector('.crumb')?.textContent).toContain('in Garden');
    key(titleField(), 'Enter', { metaKey: true });
    expect(made('Order seeds')).toMatchObject({ project_id: null, interest_id: garden });
    ui.showInterest(garden);
    flushSync();
    expect(home()).toBe('Garden');
    // A topic named in the line wins over the area showing.
    type(titleField(), 'Sharpen the shears @home');
    key(titleField(), 'Enter', { metaKey: true });
    expect(made('Sharpen the shears')).toMatchObject({ project_id: 'home', interest_id: null });
    unmount(comp);
  });

  it('asks for a topic or an area before making a note with no home', async () => {
    const { session, comp } = await setup(QuickAdd, (ui) => ui.newNote());
    const hint = () => document.querySelector('.hint')?.textContent?.trim();
    expect(hint()).toBe('A note needs a topic or an area: pick one');
    const title = titleField();
    type(title, 'Paint colours');
    key(title, 'Enter');
    expect([...session.replica.tasks.values()].some((i) => i.title === 'Paint colours')).toBe(false);
    type(title, 'Paint colours @home');
    expect(hint()).toBe('# label · @ topic or area');
    key(title, 'Enter');
    expect([...session.replica.tasks.values()].find((i) => i.title === 'Paint colours')).toMatchObject({ kind: 'note', project_id: 'home' });
    unmount(comp);
  });

  it("starts as a note from a topic's notes, and the switch makes it a task", async () => {
    const { session, comp } = await setup(QuickAdd, (ui) => {
      ui.showProject('home');
      ui.pageTab = 'notes';
      ui.adding = '';
    });
    expect(document.querySelector('.crumb')?.textContent).toContain('New note');
    [...document.querySelectorAll<HTMLButtonElement>('.chips [role="radio"]')].find((b) => b.textContent?.trim() === 'Task')!.click();
    flushSync();
    expect(document.querySelector('.crumb')?.textContent).toContain('New task');
    const title = titleField();
    type(title, 'Fix the gate fri');
    key(title, 'Enter');
    const made = [...session.replica.tasks.values()].find((i) => i.title === 'Fix the gate')!;
    expect(made.kind).toBe('task');
    expect(made.due).not.toBeNull();
    unmount(comp);
  });

  it('switches space from the crumb and cycles status', async () => {
    const { target, session, ui, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    document.querySelector<HTMLButtonElement>('.space')!.click();
    flushSync();
    expect(document.querySelector('.num')?.textContent).toBe('WRK-42');
    type(estimateField(), '2h');
    const status = [...document.querySelectorAll('button')].find((b) => b.title === 'Status')!;
    status.click();
    flushSync();
    type(titleField(), 'Write the plan');
    key(document.querySelector('textarea')!, 'Enter', { metaKey: true });
    const made = [...session.replica.tasks.values()].find((i) => i.title === 'Write the plan')!;
    expect(made).toMatchObject({ space_id: 'w', status: 'in_progress' });
    // ⌘↵ keeps the box open, empty, for the next one.
    expect(ui.adding).not.toBeNull();
    expect(titleField().value).toBe('');
    unmount(comp);
  });

  it('starts in Backlog with no estimate and holds Todo until one is given', async () => {
    const { session, comp } = await setup(QuickAdd, (ui) => (ui.adding = ''));
    const chips = () => document.querySelector('.chips')!.textContent;
    const create = () => [...document.querySelectorAll('button')].find((b) => b.type === 'submit')!;
    type(titleField(), 'Clean the garage');
    expect(chips()).toContain('Backlog');
    type(estimateField(), '45m');
    expect(chips()).toContain('Todo');
    type(estimateField(), '');
    expect(chips()).toContain('Backlog');
    // Picking Todo by hand without an estimate holds the task back and says why.
    [...document.querySelectorAll('button')].find((b) => b.title === 'Status')!.click();
    flushSync();
    expect(chips()).toContain('Todo');
    expect(create().disabled).toBe(true);
    expect(document.querySelector('.hint')?.textContent).toContain('needs an estimate');
    key(titleField(), 'Enter');
    expect([...session.replica.tasks.values()].some((i) => i.title === 'Clean the garage')).toBe(false);
    type(estimateField(), '1h');
    key(titleField(), 'Enter');
    const made = [...session.replica.tasks.values()].find((i) => i.title === 'Clean the garage')!;
    expect(made).toMatchObject({ status: 'todo', estimate: 60 });
    unmount(comp);
  });
});

describe('command palette', () => {
  it('finds tasks in every space and opens one', async () => {
    const { target, ui, comp } = await setup(CommandPalette, (ui) => (ui.palette = true));
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'sweep');
    const first = document.querySelector('[role="option"]')!;
    expect(first.textContent).toContain('WRK-41');
    expect(first.querySelector('mark')?.textContent?.trim()).toBe('sweep');
    key(input, 'Enter');
    await Promise.resolve();
    expect(ui.open).toBe('i1');
    expect(ui.space).toBe('w');
    expect(ui.palette).toBe(false);
    unmount(comp);
  });

  it('shows a note as a note, with nothing to mark done', async () => {
    const { session, comp } = await setup(CommandPalette, (ui) => (ui.palette = true));
    const n1 = session.replica.create('task', { space_id: 'p', title: 'Passport office hours', kind: 'note', project_id: 'home', position: 'z' });
    flushSync();
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'office hours');
    const row = [...document.querySelectorAll('[role="option"]')].find((o) => o.textContent?.includes('Passport office hours'))!;
    expect(row.querySelector('.mica-status-icon')).toBeNull();
    expect(row.querySelector('.mica-icon')).not.toBeNull();
    expect(document.body.textContent).not.toContain('Mark done');
    key(input, 'Enter', { metaKey: !!isApple(), ctrlKey: !isApple() });
    await Promise.resolve();
    expect(session.replica.tasks.get(n1)!.status).not.toBe('done');
    unmount(comp);
  });

  it('marks done with ⌘↵, runs commands, and hands text to quick-add with ⌥↵', async () => {
    const { target, session, ui, comp } = await setup(CommandPalette, (ui) => (ui.palette = true));
    const input = () => document.querySelector<HTMLInputElement>('input')!;
    type(input(), 'PER-3');
    key(input(), 'Enter', isApple() ? { metaKey: true } : { ctrlKey: true });
    await Promise.resolve();
    expect(session.replica.tasks.get('i2')!.status).toBe('done');
    expect(ui.palette).toBe(false);

    ui.palette = true;
    flushSync();
    type(input(), 'board');
    key(input(), 'Enter');
    await Promise.resolve();
    expect(ui.layout).toBe('board');

    ui.palette = true;
    flushSync();
    type(input(), 'Buy stamps');
    key(input(), 'Enter', { altKey: true });
    expect(ui.adding).toBe('Buy stamps');
    unmount(comp);
  });

  it('creates a topic, habit or area with the New menu shortcuts', async () => {
    const { target, ui, comp } = await setup(CommandPalette, (ui) => (ui.palette = true));
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'create');
    const rows = [...document.querySelectorAll('[role="option"]')].map((o) => o.textContent?.replace(/\s+/g, ' ').trim());
    expect(rows).toEqual([
      'Create task C',
      'Create note NN',
      'Create topic NT',
      'Create habit NH',
      'Create area NA',
      'Create space',
      'New area “create” Starts active',
    ]);
    type(input, 'create topic');
    key(input, 'Enter');
    await Promise.resolve();
    expect(ui.ask).toEqual({ kind: 'new-topic', area: null });
    unmount(comp);
  });

  it('moves the selected task to another space or topic', async () => {
    const { ui, comp } = await setup(CommandPalette, (ui) => {
      ui.palette = true;
      ui.selected = 'i2';
    });
    const input = document.querySelector<HTMLInputElement>('input')!;
    type(input, 'move');
    const rows = [...document.querySelectorAll('[role="option"]')].map((o) => o.textContent?.replace(/\s+/g, ' ').trim());
    expect(rows.slice(0, 2)).toEqual(['Move PER-3 to topic… M', 'Move PER-3 to space…']);
    type(input, 'to space');
    key(input, 'Enter');
    await Promise.resolve();
    expect(ui.moving).toBe('space');
    unmount(comp);
  });
});
