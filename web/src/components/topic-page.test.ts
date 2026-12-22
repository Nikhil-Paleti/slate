// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { setAreas } from '../lib/areas';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { lastToast } from '../lib/test/toast';
import { Ui } from '../lib/ui.svelte';
import TaskList from './TaskList.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'project' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('project', 'q1', { space_id: 'w', name: 'Q1 planning', description: '# Set the **goals**', status: 'active', position: 'h' });
  put('task', 'a', { space_id: 'w', project_id: 'q1', title: 'One', status: 'done' });
  put('task', 'b', { space_id: 'w', project_id: 'q1', title: 'Two', status: 'todo' });
  put('task', 'c', { space_id: 'w', project_id: 'q1', title: 'Three', status: 'canceled' });
  put('timeentry', 'e1', { task_id: 'b', ended_at: 1_800_000_000_000, started_at: 1_800_000_000_000 - 45 * 60_000 });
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
  return { ui, screen };
}

describe('topic page', () => {
  it('shows the description in full, on desktop and phone', async () => {
    for (const phone of [false, true]) {
      const { ui, screen } = await setup();
      ui.showProject('q1');
      // A project page opens on its canvas; the description heads its list.
      ui.layout = 'list';
      const target = document.createElement('div');
      document.body.append(target);
      const list = mount(TaskList, { target, props: { screen, phone } });
      flushSync();
      const about = target.querySelector('.project-header')!;
      expect(about.querySelector('.mica-prose h1')?.textContent).toBe('Set the goals');
      // The old notes list and pinned links are gone; notes are tasks now.
      expect(about.querySelector('.note, .pinned')).toBeNull();
      unmount(list);
      target.remove();
    }
  });

  it('sits under its main area, names its areas and has their menu, on the canvas too', async () => {
    const { ui, screen } = await setup();
    const r = screen.session.replica;
    ui.showProject('q1');
    const target = document.createElement('div');
    document.body.append(target);
    const page = mount(TaskList, { target, props: { screen } });
    flushSync();
    const crumbs = () => [...target.querySelectorAll('.mica-page-header nav button, .mica-page-header nav a')].map((c) => c.textContent?.trim());
    const areas = () => target.querySelector('.topic-areas')!.textContent!.replace(/\s+/g, ' ').trim();
    // Made before every topic had an area: the crumb leads to where it gets one.
    expect(crumbs()).toEqual(['Areas', 'To sort']);
    expect(areas()).toBe('Active Choose an area');
    const home = r.create('interest', { name: 'Home', state: 'active', deleted: false, position: 'a' });
    const money = r.create('interest', { name: 'Money', state: 'active', deleted: false, position: 'b' });
    setAreas(r, 'project', 'q1', [money, home]);
    flushSync();
    expect(crumbs()).toEqual(['Areas', 'Money']);
    expect(areas()).toBe('Active Money Main Home Change areas');
    const more = () => {
      [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.getAttribute('aria-label') === 'More for Q1 planning')!.click();
      flushSync();
      return [...document.querySelectorAll('[role="menuitem"]')].map((m) => m.textContent?.trim());
    };
    // Its state and its areas are under the title, so the menu leaves them out.
    expect(more()).toEqual(['Rename', 'Make it an area', 'Close', 'Delete']);
    [...target.querySelectorAll<HTMLElement>('.topic-areas button')].find((b) => b.textContent?.trim() === 'Home')!.click();
    expect([ui.page, ui.interest]).toEqual(['interest', home]);
    unmount(page);
    target.remove();
  });

  it('changes its state from the button under the title', async () => {
    const { ui, screen } = await setup();
    ui.showProject('q1');
    const target = document.createElement('div');
    document.body.append(target);
    const page = mount(TaskList, { target, props: { screen } });
    flushSync();
    const state = () => target.querySelector<HTMLButtonElement>('button[aria-label^="State: "]')!;
    expect(state().textContent?.trim()).toBe('Active');
    state().click();
    flushSync();
    const choices = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')];
    expect(choices.map((c) => [c.textContent?.trim(), c.getAttribute('aria-checked')])).toEqual([['Planned', 'false'], ['Active', 'true'], ['Paused', 'false']]);
    choices[2]!.click();
    flushSync();
    expect(screen.session.replica.projects.get('q1')!.status).toBe('paused');
    expect(state().getAttribute('aria-label')).toBe('State: Paused');
    unmount(page);
    target.remove();
  });

  it('says it is closed, and reopens from the top with Undo', async () => {
    const { ui, screen } = await setup();
    const r = screen.session.replica;
    const home = r.create('interest', { name: 'Home', state: 'archived', deleted: false, position: 'a' });
    setAreas(r, 'project', 'q1', [home]);
    r.edit('project', 'q1', { status: 'done', archived_at: 5 });
    ui.showProject('q1');
    const target = document.createElement('div');
    document.body.append(target);
    const page = mount(TaskList, { target, props: { screen } });
    flushSync();
    const reopen = () => [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.trim() === 'Reopen');
    const state = () => [r.projects.get('q1')!.status, r.projects.get('q1')!.archived_at, r.interests.get(home)!.state];
    expect(target.querySelector('.mica-page-header')!.textContent).toContain('Closed');
    reopen()!.click();
    flushSync();
    // Its one area was closed, so it opens too: the topic would be out of sight without it.
    expect(state()).toEqual(['active', null, 'active']);
    expect(lastToast()!.text).toBe(`Reopened ${r.projects.get('q1')!.name} and Home`);
    expect(reopen()).toBeUndefined();
    lastToast()!.undo!();
    flushSync();
    expect(state()).toEqual(['done', 5, 'archived']);
    expect(reopen()).toBeDefined();
    unmount(page);
    target.remove();
  });
});
