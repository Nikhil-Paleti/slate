// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { setSpaces } from '../lib/space-items';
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
  const put = (entity: 'task' | 'topic' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('topic', 'q1', { name: 'Q1 planning', description: '# Set the **goals**', status: 'active', position: 'h' });
  put('task', 'a', { topic_id: 'q1', title: 'One', status: 'done' });
  put('task', 'b', { topic_id: 'q1', title: 'Two', status: 'todo' });
  put('task', 'c', { topic_id: 'q1', title: 'Three', status: 'canceled' });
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
  it('has its description under its name in every view, on desktop and phone', async () => {
    for (const phone of [false, true]) {
      const { ui, screen } = await setup();
      ui.showTopic('q1');
      const target = document.createElement('div');
      document.body.append(target);
      const list = mount(TaskList, { target, props: { screen, phone } });
      for (const layout of ['list', 'board', 'canvas'] as const) {
        ui.layout = layout;
        flushSync();
        expect(target.querySelectorAll('.about').length).toBe(1);
        expect(target.querySelector('.mica-page-header .about .mica-prose h1')?.textContent).toBe('Set the goals');
      }
      unmount(list);
      target.remove();
    }
  });

  it('saves what he wrote to the topic he wrote it in, when he goes to another at once', async () => {
    const { ui, screen } = await setup();
    const r = screen.session.replica;
    const other = r.create('topic', { name: 'Q2', description: 'Later', status: 'active', position: 'i' });
    ui.showTopic('q1');
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen } });
    flushSync();
    const e = new Event('paste', { bubbles: true, cancelable: true });
    Object.assign(e, { clipboardData: { files: [], types: ['text/plain'], getData: (t: string) => (t === 'text/plain' ? 'Mine ' : '') } });
    target.querySelector('.about [contenteditable="true"]')!.dispatchEvent(e);
    ui.showTopic(other);
    flushSync();
    expect(r.topics.get('q1')!.description).toBe('# Mine Set the **goals**');
    expect(r.topics.get(other)!.description).toBe('Later');
    expect(target.querySelector('.about .mica-prose')?.textContent).toBe('Later');
    unmount(list);
    target.remove();
  });

  it('hides its description behind an arrow, for this topic alone', async () => {
    const { ui, screen } = await setup();
    screen.session.replica.create('topic', { name: 'Q2', description: 'Next', status: 'active', deleted: false, position: 'i' });
    const other = [...screen.session.replica.topics.values()].find((p) => p.name === 'Q2')!.id;
    ui.showTopic('q1');
    const target = document.createElement('div');
    document.body.append(target);
    const page = mount(TaskList, { target, props: { screen } });
    flushSync();
    target.querySelector<HTMLButtonElement>('button[aria-label="Hide description"]')!.click();
    flushSync();
    expect(target.querySelector('.about')).toBeNull();
    ui.showTopic(other);
    flushSync();
    expect(target.querySelector('.about')?.textContent).toContain('Next');
    ui.showTopic('q1');
    flushSync();
    expect(target.querySelector('.about')).toBeNull();
    unmount(page);
    target.remove();
  });

  it('sits under its main space, names its spaces and has their menu, on the canvas too', async () => {
    const { ui, screen } = await setup();
    const r = screen.session.replica;
    ui.showTopic('q1');
    const target = document.createElement('div');
    document.body.append(target);
    const page = mount(TaskList, { target, props: { screen } });
    flushSync();
    const crumbs = () => [...target.querySelectorAll('.mica-page-header nav button, .mica-page-header nav a')].map((c) => c.textContent?.trim());
    const spaces = () => target.querySelector('.topic-spaces')!.textContent!.replace(/\s+/g, ' ').trim();
    // Made before every topic had a space: the crumb leads to where it gets one.
    expect(crumbs()).toEqual(['Spaces', 'To sort']);
    expect(spaces()).toBe('Active Choose a space');
    const home = r.create('space', { name: 'Home', state: 'active', deleted: false, position: 'a' });
    const money = r.create('space', { name: 'Money', state: 'active', deleted: false, position: 'b' });
    setSpaces(r, 'topic', 'q1', [money, home]);
    flushSync();
    expect(crumbs()).toEqual(['Spaces', 'Money']);
    expect(spaces()).toBe('Active Money Main Home Change spaces');
    const more = () => {
      [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.getAttribute('aria-label') === 'More for Q1 planning')!.click();
      flushSync();
      return [...document.querySelectorAll('[role="menuitem"]')].map((m) => m.textContent?.trim());
    };
    // Its state and its spaces are under the title, so the menu leaves them out.
    expect(more()).toEqual(['Edit', 'Make it a space', 'Close', 'Delete']);
    [...target.querySelectorAll<HTMLElement>('.topic-spaces button')].find((b) => b.textContent?.trim() === 'Home')!.click();
    expect([ui.page, ui.space]).toEqual(['space', home]);
    unmount(page);
    target.remove();
  });

  it('changes its state from the button under the title', async () => {
    const { ui, screen } = await setup();
    ui.showTopic('q1');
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
    expect(screen.session.replica.topics.get('q1')!.status).toBe('paused');
    expect(state().getAttribute('aria-label')).toBe('State: Paused');
    unmount(page);
    target.remove();
  });

  it('says it is closed, and reopens from the top with Undo', async () => {
    const { ui, screen } = await setup();
    const r = screen.session.replica;
    const home = r.create('space', { name: 'Home', state: 'archived', deleted: false, position: 'a' });
    setSpaces(r, 'topic', 'q1', [home]);
    r.edit('topic', 'q1', { status: 'done', archived_at: 5 });
    ui.showTopic('q1');
    const target = document.createElement('div');
    document.body.append(target);
    const page = mount(TaskList, { target, props: { screen } });
    flushSync();
    const reopen = () => [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.trim() === 'Reopen');
    const state = () => [r.topics.get('q1')!.status, r.topics.get('q1')!.archived_at, r.spaces.get(home)!.state];
    expect(target.querySelector('.mica-page-header')!.textContent).toContain('Closed');
    reopen()!.click();
    flushSync();
    // Its one space was closed, so it opens too: the topic would be out of sight without it.
    expect(state()).toEqual(['active', null, 'active']);
    expect(lastToast()!.text).toBe(`Reopened ${r.topics.get('q1')!.name} and Home`);
    expect(reopen()).toBeUndefined();
    lastToast()!.undo!();
    flushSync();
    expect(state()).toEqual(['done', 5, 'archived']);
    expect(reopen()).toBeDefined();
    unmount(page);
    target.remove();
  });
});
