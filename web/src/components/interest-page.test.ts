// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { field } from '../lib/test/field';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import WithDialogs from '../lib/test/WithDialogs.svelte';
import InterestPage from './InterestPage.svelte';

const HOUR = 60 * 60 * 1000;

async function interestPage(prep?: (put: (entity: Entity, id: string, fields: Record<string, unknown>) => void) => void) {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: Entity, id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  const now = Date.now();
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  put('interest', 'k', { name: 'Kernels', why: 'Write fast GPU code', notes: 'GPU **kernels**', state: 'active', position: 'a', budget: { w: 240 } });
  put('project', 'flash', { space_id: 'w', name: 'Flash attention', interest_id: 'k', status: 'active', position: 'a' });
  put('task', 't1', { space_id: 'w', project_id: 'flash', title: 'Tile the softmax', status: 'in_progress', number: 7 });
  put('task', 't2', { space_id: 'p', interest_id: 'k', title: 'Read the CUDA book', status: 'todo', number: 3 });
  put('timeentry', 'e1', { task_id: 't1', started_at: now - 3 * HOUR, ended_at: now - HOUR });
  prep?.(put);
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
  ui.showSpace('all');
  ui.showInterest('k');
  // These tests read its lists; it opens on its canvas.
  ui.pageTab = 'tasks';
  const screen = new Screen(session, ui);
  document.body.replaceChildren();
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(WithDialogs, {
    target,
    props: {
      page: InterestPage,
      screen,
      get interest() {
        return session.replica.interests.get('k')!;
      },
    },
  });
  flushSync();
  return { session, ui, screen, target, comp };
}

/** Lets a group finish unfolding: unmounted midway, its animation rejects. */
const unfolded = () => new Promise((r) => setTimeout(r, 300));

describe('area page', () => {
  it('shows the name, why, state, week against budget and the last 8 weeks', async () => {
    const { target, ui, comp } = await interestPage();
    expect(target.querySelector('h1')?.textContent).toBe('Kernels');
    // A one-line glyph beside the title, not a tile that spills over the why.
    expect(target.querySelector('.mica-page-header-icon .mica-icon')).not.toBeNull();
    expect(target.querySelector('.mica-page-header-icon .mica-icon-chip')).toBeNull();
    expect(target.textContent).toContain('Write fast GPU code');
    expect(target.textContent).toContain('Active');
    const meter = target.querySelector('.interest-week')!;
    expect(meter.textContent).toContain('2h');
    expect(meter.textContent).toContain('4h');
    expect(target.querySelector('.mica-sparkbars [role="table"]')?.getAttribute('aria-label')).toContain('last 8 weeks');
    expect(target.querySelector('.history figcaption')?.textContent).toBe('Last 8 weeks');
    // One line up top; the tasks come before the charts and the description.
    expect(target.querySelector('.summary')?.textContent).toContain('2h of 4h this week');
    const order = [...target.querySelectorAll('.body > *')].map((el) => el.getAttribute('aria-label'));
    expect(order.indexOf('Tasks')).toBeLessThan(order.indexOf('This week'));

    const back = [...target.querySelectorAll<HTMLButtonElement>('nav button')].find((b) => b.textContent?.trim() === 'Areas')!;
    back.click();
    expect([ui.page, ui.interest]).toEqual(['interests', null]);
    unmount(comp);
  });

  it('changes its state from the button under the title', async () => {
    const { target, session, comp } = await interestPage();
    const state = () => target.querySelector<HTMLButtonElement>('.summary button[aria-label^="State: "]');
    state()!.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find((m) => m.textContent?.includes('Someday'))!.click();
    flushSync();
    expect(session.replica.interests.get('k')!.state).toBe('someday');
    expect(state()!.textContent?.trim()).toBe('Someday');
    // Closed, it says so there, with Reopen beside it.
    session.replica.edit('interest', 'k', { state: 'archived' });
    flushSync();
    expect(state()).toBeNull();
    expect(target.querySelector('.summary')!.textContent).toMatch(/Closed\s*Reopen/);
    unmount(comp);
  });

  it('says nothing was tracked instead of drawing eight empty bars', async () => {
    const { target, session, comp } = await interestPage();
    session.replica.edit('timeentry', 'e1', { deleted: true });
    flushSync();
    expect(target.querySelector('.history .mica-sparkbars')).toBeNull();
    expect(target.querySelector('.history')?.textContent).toContain('Nothing tracked yet');
    unmount(comp);
  });

  it('shows its description', async () => {
    const { target, comp } = await interestPage();
    expect(target.querySelector('.body strong')?.textContent).toBe('kernels');
    unmount(comp);
  });

  it('lists its open tasks by topic, loose ones last, and adds one under it', async () => {
    const { target, ui, comp } = await interestPage((put) => {
      put('project', 'quiet', { space_id: 'w', name: 'Quiet one', interest_id: 'k', status: 'active', position: 'b' });
      put('task', 'done1', { space_id: 'p', interest_id: 'k', title: 'Old chapter', status: 'done', number: 4 });
      put('task', 'n1', { space_id: 'p', interest_id: 'k', title: 'A link', kind: 'note', number: 5 });
    });
    const groups = [...target.querySelectorAll('.tasks .mica-list-group')];
    const titles = groups.map((g) => g.querySelector('.mica-list-group-title')?.textContent?.trim());
    expect(titles).toEqual(['Flash attention', 'Quiet one', 'No topic']);
    expect(groups[0]!.textContent).toContain('Tile the softmax');
    expect(groups[1]!.querySelector('.empty')?.textContent).toContain('No open tasks.');
    [...groups[1]!.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Open')!.click();
    expect([ui.page, ui.project]).toEqual(['tasks', 'quiet']);
    ui.showInterest('k');
    ui.pageTab = 'tasks';
    flushSync();
    expect(groups[2]!.textContent).toContain('Read the CUDA book');
    expect(target.textContent).not.toContain('Old chapter');
    expect(target.textContent).not.toContain('A link');

    target.querySelector<HTMLButtonElement>('[data-task="t2"] .open')!.click();
    expect(ui.open).toBe('t2');
    [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.includes('New task'))!.click();
    expect(ui.adding).toBe('');
    unmount(comp);
  });

  it('filters its tasks, and brings done ones in when asked', async () => {
    const { target, screen, comp } = await interestPage((put) => {
      put('project', 'quiet', { space_id: 'w', name: 'Quiet one', interest_id: 'k', status: 'active', position: 'b' });
      put('task', 'done1', { space_id: 'p', interest_id: 'k', title: 'Old chapter', status: 'done', number: 4 });
    });
    const titles = () => [...target.querySelectorAll('.tasks .mica-list-group-title')].map((t) => t.textContent?.trim());
    const count = (name: string) => screen.filterOptions('status').find((o) => o.name === name)?.count;
    expect([...target.querySelectorAll('[data-filter]')].map((c) => c.getAttribute('data-filter'))).toEqual(['status', 'priority', 'due', 'topic']);
    expect([count('Todo'), count('Done')]).toEqual([1, 1]);
    // No priority on any of the three, but the done one isn't on the page.
    expect(screen.filterOptions('priority').at(-1)!.count).toBe(2);

    screen.filter({ status: ['done'] });
    flushSync();
    expect(target.textContent).toContain('Old chapter');
    expect(target.textContent).not.toContain('Read the CUDA book');
    // A topic with nothing that fits goes too.
    expect(titles()).toEqual(['No topic']);

    screen.filter({ topic: ['flash'], priority: ['1'] });
    flushSync();
    expect(target.textContent).toContain('No tasks match');
    [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Clear filters')!.click();
    flushSync();
    expect(titles()).toEqual(['Flash attention', 'Quiet one', 'No topic']);
    unmount(comp);
  });

  it('groups by status or priority too, apart from the other lists', async () => {
    const { target, ui, screen, comp } = await interestPage();
    screen.group('status');
    flushSync();
    expect([...target.querySelectorAll('.tasks .mica-list-group-title')].map((t) => t.textContent?.trim())).toEqual(['In progress', 'Todo']);
    // Each row names its topic once the headings don't.
    expect(target.querySelector('[data-task="t1"]')!.textContent).toContain('Flash attention');
    expect([ui.groupBy, new Ui(localStorage).areaGroupBy]).toEqual(['status', 'status']);
    unmount(comp);
  });

  it('shows its open tasks on a board, and opens on it again', async () => {
    const { target, ui, screen, comp } = await interestPage();
    [...target.querySelectorAll<HTMLButtonElement>('.view-bar [role="radio"]')].find((b) => b.textContent?.includes('Board'))!.click();
    flushSync();
    expect(new Ui(localStorage).view).toBe('board');
    expect(screen.columns.map((c) => [c.name, c.tasks.length])).toEqual([['Backlog', 0], ['Todo', 1], ['In progress', 1]]);
    expect(target.querySelector('.board [data-task="t1"]')!.textContent).toContain('Flash attention');
    // It has no topic columns, and the week stays with the list.
    expect(target.querySelector('.view-bar')!.textContent).toContain('Group: Status');
    expect(target.querySelector('.week')).toBeNull();
    ui.showAs('list');
    flushSync();
    expect(target.querySelector('.view-bar')!.textContent).toContain('Group: Topic');
    unmount(comp);
  });

  it('shows the notes of the area and of its topics, by topic, and adds one', async () => {
    const { target, ui, comp } = await interestPage((put) => {
      put('interest', 'papers', { name: 'Papers', state: 'active', position: 'b' });
      put('project', 'quiet', { space_id: 'w', name: 'Quiet one', interest_id: 'k', status: 'active', position: 'b' });
      put('project', 'put-away', { space_id: 'w', name: 'Put away', interest_id: 'k', status: 'active', position: 'c', archived_at: 5 });
      put('areaitem', 'flash-papers', { interest_id: 'papers', project_id: 'flash' });
      put('task', 'n1', { space_id: 'p', interest_id: 'k', title: 'CUTLASS docs', kind: 'note', number: 5 });
      put('task', 'n2', { space_id: 'w', project_id: 'flash', title: 'Paper link', kind: 'note', number: 8 });
      put('task', 'n3', { space_id: 'w', project_id: 'flash', title: 'Old draft', kind: 'note', status: 'done', number: 9 });
      put('task', 'n4', { space_id: 'w', project_id: 'put-away', title: 'Gone with it', kind: 'note', number: 10 });
    });
    const tab = (name: string) => [...target.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent?.trim() === name)!;
    tab('Notes').click();
    flushSync();
    expect(ui.pageTab).toBe('notes');
    expect(target.textContent).toContain('CUTLASS docs');
    const groups = () => [...target.querySelectorAll('.notes .mica-list-group')];
    // Only topics with notes show, then the area's own; done ones share a group.
    expect(groups().map((g) => g.querySelector('.mica-list-group-title')?.textContent?.trim())).toEqual(['Flash attention', 'No topic', 'Done']);
    expect(groups()[0]!.textContent).toContain('Paper link');
    expect(groups()[0]!.textContent).toContain('Also in Papers');
    expect(target.textContent).not.toContain('Gone with it');
    expect(target.textContent).not.toContain('Tile the softmax');
    [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.includes('New note'))!.click();
    expect([ui.adding, ui.addingNote]).toEqual(['', true]);

    // Another interest opens on its canvas.
    ui.showInterest('other');
    expect(ui.pageTab).toBe('canvas');
    unmount(comp);
  });

  it('filters its notes by label, and by nothing else', async () => {
    const { target, ui, screen, comp } = await interestPage((put) => {
      put('label', 'l', { space_id: 'w', name: 'gpu', color: '#4b4acf' });
      put('task', 'n1', { space_id: 'p', interest_id: 'k', title: 'CUTLASS docs', kind: 'note', labels: ['l'], number: 5 });
      put('task', 'n2', { space_id: 'w', project_id: 'flash', title: 'Paper link', kind: 'note', number: 8 });
    });
    screen.filter({ status: ['in_progress'] });
    ui.showAs('notes');
    flushSync();
    const shown = () => [...target.querySelectorAll('.notes [data-task]')].map((n) => n.getAttribute('data-task')).sort();
    expect([...target.querySelectorAll('[data-filter]')].map((c) => c.getAttribute('data-filter'))).toEqual(['label']);
    // The list's status filter waits for the list.
    expect(shown()).toEqual(['n1', 'n2']);
    screen.filter({ ...screen.filters, label: ['l'] });
    flushSync();
    expect(shown()).toEqual(['n1']);
    screen.session.replica.edit('task', 'n1', { labels: [] });
    flushSync();
    expect(target.textContent).toContain('No notes match');
    [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Clear filter')!.click();
    flushSync();
    expect(shown()).toEqual(['n1', 'n2']);
    expect(screen.filters).toEqual({ status: ['in_progress'] });
    unmount(comp);
  });

  it('says which topic a done note is from under its title', async () => {
    const { target, ui, comp } = await interestPage((put) => {
      put('task', 'n1', { space_id: 'w', project_id: 'flash', title: 'Old draft', kind: 'note', status: 'done', number: 9 });
      put('task', 'n2', { space_id: 'w', interest_id: 'k', title: 'Old link', kind: 'note', status: 'done', number: 10 });
    });
    ui.pageTab = 'notes';
    flushSync();
    [...target.querySelectorAll<HTMLElement>('.mica-list-group-toggle')].at(-1)!.click();
    flushSync();
    const under = (id: string) => target.querySelector(`[data-task="${id}"] .mica-list-row-description`)?.textContent?.trim();
    expect(under('n1')).toBe('Flash attention');
    expect(under('n2')).toBeUndefined();
    await unfolded();
    unmount(comp);
  });

  it('names only the other areas of a topic closed on its page', async () => {
    const { target, comp } = await interestPage((put) => {
      put('interest', 'm', { name: 'Music', state: 'active', position: 'b' });
      put('project', 'own', { space_id: 'w', name: 'Only here', interest_id: 'k', status: 'done', position: 'b' });
      put('project', 'both', { space_id: 'w', name: 'In two', interest_id: 'k', status: 'done', position: 'c' });
      put('areaitem', 'both-m', { interest_id: 'm', project_id: 'both' });
    });
    const group = [...target.querySelectorAll<HTMLElement>('.mica-list-group')].find((g) => g.textContent?.includes('Closed topics'))!;
    group.querySelector<HTMLElement>('.mica-list-group-toggle')!.click();
    flushSync();
    expect(group.textContent).toContain('Also in Music');
    expect(group.textContent).not.toContain('Kernels');
    await unfolded();
    unmount(comp);
  });

  it('lists its habits under the header, each opening its habit', async () => {
    const { target, ui, comp } = await interestPage((put) => {
      put('habit', 'h1', { space_id: 'p', name: 'Read a paper', interest_id: 'k', schedule: { per_week: 3 }, target: 1, position: 'a' });
    });
    const habit = [...target.querySelectorAll<HTMLButtonElement>('.habits button')];
    expect(habit.map((b) => b.querySelector('.mica-button-text')?.textContent?.trim() ?? b.textContent?.trim())).toEqual(['Read a paper']);
    habit[0]!.click();
    expect([ui.page, ui.habit]).toEqual(['habits', 'h1']);
    unmount(comp);
  });

  it('edits the area in a dialog and deletes it from there', async () => {
    const { target, session, ui, comp } = await interestPage();
    target.querySelector<HTMLButtonElement>('button[aria-label="More for Kernels"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => m.textContent?.trim() === 'Edit')!.click();
    flushSync();
    expect(ui.editingInterest).toBe(true);
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(dialog.textContent).toContain('Edit area');
    expect(dialog.textContent).toContain('Hours a week');
    const name = field(document, 'Name');
    name.value = 'GPU kernels';
    name.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(session.replica.interests.get('k')!.name).toBe('GPU kernels');
    expect(target.querySelector('h1')?.textContent).toBe('GPU kernels');

    [...dialog.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Delete')!.click();
    flushSync();
    // It asks first, naming what goes along.
    expect(session.replica.interests.get('k')!.deleted).toBe(false);
    const ask = [...document.querySelectorAll('.mica-dialog')].find((d) => d.textContent?.includes('Delete GPU kernels?'))!;
    expect(ask.textContent).toContain('Flash attention');
    [...ask.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Delete area')!.click();
    flushSync();
    expect(session.replica.interests.get('k')!.deleted).toBe(true);
    expect([ui.page, ui.editingInterest]).toEqual(['interests', false]);
    unmount(comp);
  });

  it('gives an area a color of its own, and takes it back', async () => {
    const { session, ui, comp } = await interestPage();
    ui.editingInterest = true;
    flushSync();
    const picker = () => document.querySelector<HTMLElement>('.own-color')!;
    const color = (name: string) => picker().querySelector<HTMLElement>(`[role="radio"][aria-label="${name}"]`)!;
    const clear = () => [...picker().querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Clear color');
    expect(picker().querySelector('[aria-checked="true"]')).toBeNull();
    expect(clear()).toBeUndefined();
    color('Cyan').click();
    flushSync();
    expect(session.replica.interests.get('k')!.color).toBe('teal');
    expect(color('Cyan').getAttribute('aria-checked')).toBe('true');
    clear()!.click();
    flushSync();
    expect(session.replica.interests.get('k')!.color).toBe('');
    expect(picker().querySelector('[aria-checked="true"]')).toBeNull();
    unmount(comp);
  });

  it('edits why it matters, and closes and reopens it from the dialog', async () => {
    const { session, ui, comp } = await interestPage();
    ui.editingInterest = true;
    flushSync();
    const why = field(document, 'Why it matters');
    why.value = '  Write the attention kernel myself ';
    why.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    const k = () => session.replica.interests.get('k')!;
    expect(k().why).toBe('Write the attention kernel myself');
    const dialog = document.querySelector('[role="dialog"]')!;
    [...dialog.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Close area')!.click();
    flushSync();
    expect(k().state).toBe('active');
    [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Close area')!.click();
    flushSync();
    expect(k().state).toBe('archived');
    ui.showInterest('k');
    ui.editingInterest = true;
    flushSync();
    const open = document.querySelector('[role="dialog"]')!;
    expect(open.textContent).not.toContain('State');
    [...open.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Reopen')!.click();
    flushSync();
    expect(k().state).toBe('active');
    unmount(comp);
  });

  it('gives it hours a week in each space from the dialog, and clears them', async () => {
    const { session, ui, comp } = await interestPage();
    ui.editingInterest = true;
    flushSync();
    const dialog = document.querySelector<HTMLElement>('[role="dialog"]')!;
    const pickers = [...dialog.querySelectorAll<HTMLElement>('[role="group"]')].filter((g) => g.querySelector('input'));
    expect(dialog.textContent).toContain('In Work');
    expect(dialog.textContent).toContain('In Personal');
    const preset = (group: HTMLElement, text: string) =>
      [...group.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === text)!;
    preset(pickers[0]!, '4h').click();
    preset(pickers[1]!, '1h').click();
    flushSync();
    expect(session.replica.interests.get('k')!.budget).toEqual({ w: 240, p: 60 });

    for (const box of pickers.map((g) => g.querySelector<HTMLInputElement>('input')!)) {
      box.value = '';
      box.dispatchEvent(new Event('input', { bubbles: true }));
      box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    }
    flushSync();
    expect(session.replica.interests.get('k')!.budget).toBeNull();
    unmount(comp);
  });

  it('warns in the dialog when its hours go past the week', async () => {
    const { session, ui, comp } = await interestPage();
    session.replica.edit('space', 'w', { weekly_min: 60 });
    ui.editingInterest = true;
    flushSync();
    const note = () => document.querySelector('[role="dialog"] .over')?.textContent?.trim();
    expect(note()).toBe('This week: Work 3h over your 1h.');
    unmount(comp);
  });

  it('stays on the area after a reload', async () => {
    const { comp } = await interestPage();
    const again = new Ui(localStorage);
    expect([again.page, again.interest]).toEqual(['interest', 'k']);
    unmount(comp);
  });

  it('shows its canvas with the work homed on the area itself', async () => {
    const { ui, target, comp, session } = await interestPage();
    const show = target.querySelector('.view-bar [aria-label="View"]')!;
    expect(show.textContent).toContain('Canvas');
    ui.pageTab = 'canvas';
    flushSync();
    expect(target.querySelector('.mica-canvas-surface')).not.toBeNull();
    // The week and the lists give the canvas their room.
    expect(target.querySelector('.week')).toBeNull();
    expect(session.replica.canvases.get('canvas_k')).toMatchObject({ interest_id: 'k', project_id: null });
    const items = [...target.querySelectorAll('.mica-canvas-item')].map((i) => i.textContent ?? '');
    expect(items.length).toBe(1);
    expect(items[0]).toContain('Read the CUDA book');
    // A task of one of its projects belongs on that project's canvas.
    expect(target.textContent).not.toContain('Tile the softmax');
    unmount(comp);
  });
});
