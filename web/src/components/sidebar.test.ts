// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import Sidebar from './Sidebar.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'topic', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('topic', 'home', { name: 'Home', position: 'a' });
  put('task', 'i1', { title: 'Profile the sweep', old_id: 'WRK-1', status: 'todo' });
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
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Sidebar, { target, props: { screen } });
  flushSync();
  return { ui, target, comp, screen };
}

const button = (root: ParentNode, name: string) =>
  [...root.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.trim() === name)!;

describe('sidebar', () => {
  it('shows the logo and the name above New, read out once', async () => {
    const { target, comp } = await setup();
    const brand = target.querySelector('.brand')!;
    expect(brand.textContent?.trim()).toBe('slate');
    expect(brand.querySelector('[data-app-mark]')?.getAttribute('aria-hidden')).toBe('true');
    expect([...brand.querySelectorAll('svg path')].map((p) => p.getAttribute('fill'))).toEqual(['#2f74fa', '#fb9800']);
    expect(brand.compareDocumentPosition(button(target, 'New')) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    unmount(comp);
  });

  it('has one New menu that creates a card, a topic, a space or a habit', async () => {
    const { ui, target, comp } = await setup();
    const buttons = [...target.querySelectorAll('button')].map((b) => b.textContent?.trim());
    expect(buttons.filter((b) => b?.startsWith('New'))).toEqual(['New']);

    button(target, 'New').click();
    flushSync();
    const items = [...document.querySelectorAll('[role="menuitem"]')].map((i) => [
      i.querySelector('.mica-menu-label')?.textContent,
      [...i.querySelectorAll('.mica-kbd-cap')].map((c) => c.textContent),
    ]);
    expect(items).toEqual([
      ['Card', ['C']],
      ['Topic', ['N', 'T']],
      ['Space', ['N', 'S']],
      ['Habit', ['N', 'H']],
    ]);
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')][1]!.click();
    flushSync();
    expect(ui.ask).toEqual({ kind: 'new-topic', space: null });
    unmount(comp);
  });

  it('opens Today, Upcoming and the Calendar, which it keeps across a reload', async () => {
    const { ui, target, comp } = await setup();
    button(target, 'Today').click();
    flushSync();
    expect(ui.page).toBe('today');
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('Today');
    expect(new Ui(localStorage).page).toBe('today');
    button(target, 'Upcoming').click();
    flushSync();
    expect(ui.page).toBe('upcoming');
    expect(new Ui(localStorage).page).toBe('upcoming');
    button(target, 'Calendar').click();
    flushSync();
    expect(ui.page).toBe('calendar');
    expect(new Ui(localStorage).page).toBe('calendar');
    unmount(comp);
  });

  it('has one Inbox, which keeps the filters it was left with', async () => {
    const { ui, target, comp, screen } = await setup();
    const r = screen.session.replica;
    r.edit('task', 'i2', { title: 'Filed', topic_id: 'home', status: 'todo' });
    r.edit('task', 'i3', { title: 'Done already', status: 'done' });
    r.edit('task', 'i4', { title: 'Call the bank', status: 'todo' });
    flushSync();
    const inbox = () => [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.includes('Inbox'))!;
    expect(inbox().querySelector('.mica-nav-item-count')).toBeNull();
    ui.showCalendar();
    screen.filter({ space: ['none'] });
    flushSync();
    inbox().click();
    flushSync();
    expect(target.querySelector('[aria-current="page"]')?.textContent).toContain('Inbox');
    expect(screen.tasks.map((t) => t.id)).toEqual(['i1', 'i3', 'i4']);
    expect(ui.page).toBe('tasks');
    screen.filter({});
    expect(screen.tasks.map((t) => t.id)).toEqual(['i1', 'i2', 'i3', 'i4']);
    unmount(comp);
  });

  it('has a short list of places, with Search beside New and Archive beside Settings', async () => {
    const { ui, target, comp } = await setup();
    const sections = [...target.querySelectorAll('.mica-nav-section')].map((s) => [
      s.querySelector('.mica-nav-section-caption span')?.textContent,
      ...[...s.querySelectorAll('.mica-nav-item-label')].map((l) => l.textContent),
    ]);
    expect(sections).toEqual([
      ['Plan', 'Inbox', 'Notes', 'Today', 'Upcoming', 'Calendar'],
      ['Track', 'Habits', 'Review'],
      ['Spaces', '1 topic to sort'],
    ]);
    target.querySelector<HTMLElement>('button[aria-label="Search"]')!.click();
    expect(ui.palette).toBe(true);
    const archive = () => target.querySelector<HTMLElement>('button[aria-label="Archive"]')!;
    archive().click();
    flushSync();
    expect(ui.page).toBe('archive');
    expect(archive().getAttribute('aria-current')).toBe('page');
    unmount(comp);
  });

  it('shows sync as a status dot that announces changes', async () => {
    const { target, comp } = await setup();
    const status = target.querySelector<HTMLElement>('[role="status"]')!;
    expect(status.dataset.state).toBe('ok');
    expect(status.textContent).toContain('Synced');
    unmount(comp);
  });

  it('folds to its icons from its menu button, keeps the spaces for the wide menu, and remembers it', async () => {
    const { ui, target, comp } = await setup();
    const menu = () => target.querySelector<HTMLButtonElement>('.mica-sidebar-top button')!;
    expect(menu().getAttribute('aria-label')).toBe('Collapse sidebar');
    menu().click();
    flushSync();
    expect(ui.menuCollapsed).toBe(true);
    expect(new Ui(localStorage).menuCollapsed).toBe(true);
    expect(target.querySelector('.mica-sidebar')!.classList).toContain('collapsed');
    expect(menu().getAttribute('aria-label')).toBe('Expand sidebar');
    expect(target.querySelector('button[aria-label="New"]')).not.toBeNull();
    expect(target.querySelector('.sync .mica-visually-hidden')).not.toBeNull();
    ui.toggleMenu();
    flushSync();
    expect(target.querySelector('.mica-sidebar')!.classList).not.toContain('collapsed');
    unmount(comp);
  });
});
