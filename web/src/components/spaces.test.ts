// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import SpaceDialog from './SpaceDialog.svelte';
import SpacesSettings from './SpacesSettings.svelte';
import TaskList from './TaskList.svelte';
import { lastToast } from '../lib/test/toast';

async function setup(spaces: [string, string, string][] = []) {
  const server = fakeServer();
  let t = 1000;
  for (const [id, name, key] of spaces) {
    server.add({ entity: 'space', id, field: 'name', value: name, hlc: hlc(t++) });
    server.add({ entity: 'space', id, field: 'key', value: key, hlc: hlc(t++) });
  }
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  session.sync.stop();
  const ui = new Ui(localStorage);
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  return { ui, screen, session, target };
}

const type = (input: HTMLInputElement, text: string) => {
  input.value = text;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
};

const fields = () => [...document.querySelectorAll<HTMLInputElement>('.mica-dialog input')];

describe('new space', () => {
  it('shows an empty state with New space when there are no spaces', async () => {
    const { ui, screen, target } = await setup();
    const comp = mount(TaskList, { target, props: { screen } });
    flushSync();
    expect(target.textContent).toContain('No spaces yet');
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'New space')!.click();
    expect(ui.newSpace).toBe(true);
    unmount(comp);
  });

  it('fills the key from the name, saves on Enter and opens the new space', async () => {
    const { ui, screen, session, target } = await setup([['g', 'Garden', 'GAR']]);
    ui.newSpace = true;
    const comp = mount(SpaceDialog, { target, props: { screen } });
    flushSync();
    const [name, key] = fields();
    type(name!, 'Garage');
    expect(key!.value).toBe('GAR2');
    type(key!, 'shed!');
    expect(key!.value).toBe('SHED');
    type(name!, 'Workshop');
    // His own key stays.
    expect(key!.value).toBe('SHED');
    document.querySelector<HTMLFormElement>('.mica-dialog form')!.requestSubmit();
    flushSync();
    const made = [...session.replica.spaces.values()].find((s) => s.key === 'SHED')!;
    expect(made.name).toBe('Workshop');
    expect(ui.space).toBe(made.id);
    unmount(comp);
  });

  it('leaves him in Settings when it was made there', async () => {
    const { ui, screen, target } = await setup();
    ui.settings = 'spaces';
    ui.newSpace = true;
    const comp = mount(SpaceDialog, { target, props: { screen } });
    flushSync();
    type(fields()[0]!, 'Garden');
    document.querySelector<HTMLFormElement>('.mica-dialog form')!.requestSubmit();
    flushSync();
    expect([ui.settings, screen.spaceName]).toEqual(['spaces', 'Garden']);
    unmount(comp);
  });

  it('says why it can’t save, and saves nothing', async () => {
    const { ui, screen, session, target } = await setup([['g', 'Garden', 'GAR']]);
    ui.newSpace = true;
    const comp = mount(SpaceDialog, { target, props: { screen } });
    flushSync();
    const [, key] = fields();
    type(key!, 'GAR');
    document.querySelector<HTMLFormElement>('.mica-dialog form')!.requestSubmit();
    flushSync();
    expect(document.body.textContent).toContain('Give the space a name.');
    expect(document.body.textContent).toContain('Garden uses GAR already.');
    expect(session.replica.spaces.size).toBe(1);
    unmount(comp);
  });
});

const submit = () => {
  document.querySelector<HTMLFormElement>('.mica-dialog form')!.requestSubmit();
  flushSync();
};

const pick = (target: HTMLElement, space: string, item: string) => {
  target.querySelector<HTMLButtonElement>(`button[aria-label="More for ${space}"]`)!.click();
  flushSync();
  [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => m.textContent?.includes(item))!.click();
  flushSync();
};

describe('renaming a space', () => {
  it('fills in the name and key and saves both while it has no tasks', async () => {
    const { screen, session, target } = await setup([['g', 'Garden', 'GAR']]);
    const comp = mount(SpaceDialog, { target, props: { screen, spaceId: 'g' } });
    flushSync();
    expect(document.querySelector('.mica-dialog')!.textContent).toContain('Rename Garden');
    const [name, key] = fields();
    expect(name!.value).toBe('Garden');
    expect(key!.value).toBe('GAR');
    type(name!, 'Yard');
    // A rename keeps the key unless he changes it.
    expect(key!.value).toBe('GAR');
    type(key!, 'yrd');
    submit();
    const g = session.replica.spaces.get('g')!;
    expect([g.name, g.key]).toEqual(['Yard', 'YRD']);
    unmount(comp);
  });

  it('keeps the key once the space has tasks, since their ids use it', async () => {
    const { screen, session, target } = await setup([['g', 'Garden', 'GAR']]);
    session.replica.create('task', { space_id: 'g', title: 'Plant beans', status: 'todo' });
    const comp = mount(SpaceDialog, { target, props: { screen, spaceId: 'g' } });
    flushSync();
    const [name, key] = fields();
    expect(key!.disabled).toBe(true);
    expect(document.body.textContent).toContain('Its tasks use GAR in their ids');
    type(name!, 'Yard');
    submit();
    const g = session.replica.spaces.get('g')!;
    expect([g.name, g.key]).toEqual(['Yard', 'GAR']);
    unmount(comp);
  });
});

describe('manage spaces', () => {
  it('lists each space with its key and opens Rename', async () => {
    const { ui, screen, target } = await setup([
      ['g', 'Garden', 'GAR'],
      ['s', 'Side projects', 'SP'],
    ]);
    const comp = mount(SpacesSettings, { target, props: { screen } });
    flushSync();
    expect([...target.querySelectorAll('.space .name')].map((n) => n.textContent)).toEqual(['Garden', 'Side projects']);
    expect(target.textContent).toContain('SP · No hours set');
    pick(target, 'Side projects', 'Rename');
    expect(ui.renameSpace).toBe('s');
    unmount(comp);
  });

  it('deletes an empty space at once, with an Undo', async () => {
    const { ui, screen, session, target } = await setup([['g', 'Garden', 'GAR']]);
    const comp = mount(SpacesSettings, { target, props: { screen } });
    flushSync();
    pick(target, 'Garden', 'Delete');
    expect(session.replica.spaces.get('g')!.deleted).toBe(true);
    expect(document.querySelector('.mica-dialog')).toBeNull();
    lastToast()!.undo!();
    expect(session.replica.spaces.get('g')!.deleted).toBe(false);
    unmount(comp);
  });

  it('asks before deleting a space with tasks, and takes them with it', async () => {
    const { ui, screen, session, target } = await setup([
      ['g', 'Garden', 'GAR'],
      ['s', 'Side projects', 'SP'],
    ]);
    const r = session.replica;
    const a = r.create('task', { space_id: 'g', title: 'Plant beans', status: 'todo' });
    const b = r.create('task', { space_id: 'g', title: 'Water', status: 'done' });
    const gone = r.create('task', { space_id: 'g', title: 'Old', status: 'todo' });
    r.edit('task', gone, { deleted: true });
    const other = r.create('task', { space_id: 's', title: 'Blog', status: 'todo' });
    const project = r.create('project', { space_id: 'g', name: 'Beds', status: 'active', position: 'a' });
    const comp = mount(SpacesSettings, { target, props: { screen } });
    flushSync();
    pick(target, 'Garden', 'Delete');
    const dialog = document.querySelector('.mica-dialog')!;
    expect(dialog.textContent).toContain('Delete Garden?');
    expect(dialog.textContent).toContain('Its 2 tasks are deleted too.');
    expect(r.spaces.get('g')!.deleted).toBe(false);
    [...dialog.querySelectorAll('button')].find((x) => x.textContent?.trim() === 'Delete space')!.click();
    flushSync();
    expect(r.spaces.get('g')!.deleted).toBe(true);
    expect([a, b].map((id) => r.tasks.get(id)!.deleted)).toEqual([true, true]);
    expect(r.projects.get(project)!.deleted).toBe(true);
    expect(r.tasks.get(other)!.deleted).toBe(false);
    // The app moves on to the space that's left.
    expect(screen.space).toBe('s');
    lastToast()!.undo!();
    expect(r.spaces.get('g')!.deleted).toBe(false);
    expect([a, b].map((id) => r.tasks.get(id)!.deleted)).toEqual([false, false]);
    expect(r.projects.get(project)!.deleted).toBe(false);
    // A task deleted before stays deleted.
    expect(r.tasks.get(gone)!.deleted).toBe(true);
    unmount(comp);
  });
});
