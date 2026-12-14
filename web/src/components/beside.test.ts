// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import Beside from '../lib/test/Beside.svelte';
import { Ui } from '../lib/ui.svelte';

const view = window as unknown as { happyDOM: { setViewport(v: { width: number; height: number }): void } };

async function setup(width: number) {
  view.happyDOM.setViewport({ width, height: 900 });
  const server = fakeServer();
  let t = 1000;
  server.add({ entity: 'space', id: 'w', field: 'name', value: 'Work', hlc: hlc(t++) }, 'Nikhil');
  server.add({ entity: 'space', id: 'w', field: 'key', value: 'WRK', hlc: hlc(t++) }, 'Nikhil');
  for (const [field, value] of Object.entries({ space_id: 'w', title: 'Profile the sweep', number: 41 })) {
    server.add({ entity: 'task', id: 'i1', field, value, hlc: hlc(t++) }, 'Nikhil');
  }
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const ui = new Ui(localStorage);
  ui.open = 'i1';
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Beside, { target, props: { screen } });
  flushSync();
  return { ui, comp };
}

afterEach(() => {
  view.happyDOM.setViewport({ width: 1024, height: 768 });
  document.body.innerHTML = '';
  localStorage.clear();
});

describe('task panel beside the list', () => {
  it('sits beside the list from 1400px, closes from its button, and keeps its width', async () => {
    const { ui, comp } = await setup(1600);
    const panel = document.querySelector<HTMLElement>('.task-panel')!;
    expect(panel.classList).toContain('mica-side-panel');
    expect(document.querySelector('.mica-sheet')).toBeNull();
    expect(panel.querySelector('aside')?.getAttribute('aria-label')).toBe('WRK-41 Profile the sweep');
    expect(document.querySelector('.mica-split-view')?.classList).toContain('open');

    const handle = document.querySelector<HTMLElement>('[role="separator"]')!;
    handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
    flushSync();
    expect(ui.panelWidth).toBe(576);

    panel.querySelector<HTMLButtonElement>('button[aria-label="Close"]')!.click();
    flushSync();
    expect(ui.open).toBeNull();
    unmount(comp);
  });

  it('is a sheet over the list on narrower screens', async () => {
    const { comp } = await setup(1200);
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
    expect(document.querySelector('.task-panel')?.classList).toContain('mica-sheet');
    expect(document.querySelector('[role="separator"]')).toBeNull();
    unmount(comp);
  });
});
