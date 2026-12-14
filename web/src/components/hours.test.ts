// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { commands } from '../lib/palette';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import HoursDialog from './HoursDialog.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  for (const [field, value] of Object.entries({ name: 'Work', key: 'WRK', position: 'a' }))
    server.add({ entity: 'space', id: 'w', field, value, hlc: hlc(t++) });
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
  return { session, ui, screen };
}

/** Types into a picker's own field and presses Enter. */
function type(input: HTMLInputElement, text: string) {
  input.value = text;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  flushSync();
}

describe('a space’s hours', () => {
  it('opens from the palette for each space', async () => {
    const { ui, screen } = await setup();
    const hours = commands(screen, () => {}).find((c) => c.label === 'Set hours for Work')!;
    hours.run();
    expect(ui.hours).toBe('w');
  });

  it('sets the week and the day, warns past what fits, and clears', async () => {
    const { session, ui, screen } = await setup();
    ui.hours = 'w';
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(HoursDialog, { target, props: { screen, spaceId: 'w' } });
    flushSync();
    const space = () => session.replica.spaces.get('w')!;
    expect([space().weekly_min, space().day_min]).toEqual([null, null]);
    expect(document.querySelector('.mica-dialog')?.textContent).toContain('Hours for Work');

    [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === '40h')!.click();
    flushSync();
    expect(space().weekly_min).toBe(2400);

    const [week, day] = document.querySelectorAll<HTMLInputElement>('.mica-dialog input');
    type(day!, '7h 30m');
    expect(space().day_min).toBe(450);

    type(week!, '200h');
    expect(space().weekly_min).toBe(2400);
    expect(document.querySelector('.mica-dialog')?.textContent).toContain('A week has 168 hours.');

    type(day!, '');
    expect(space().day_min).toBeNull();
    unmount(comp);
  });
});
