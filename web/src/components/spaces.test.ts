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
import TaskList from './TaskList.svelte';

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
