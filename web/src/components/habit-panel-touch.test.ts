// @vitest-environment happy-dom
// The habit panel's "esc" badge: shown with a keyboard, left out on a touch screen.
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';

let pointer = true;
vi.mock('../lib/keyboard.svelte', () => ({ hasPointer: () => pointer, keyHint: (k: string) => (pointer ? k : undefined) }));
const { default: HabitPanel } = await import('./HabitPanel.svelte');

async function open() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'habit', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
  put('habit', 'gym', { space_id: 'p', name: 'Gym', schedule: { every: 'day' }, target: 1, position: 'a' });
  localStorage.clear();
  const session = new Session({ storage: localStorage, store: new MemoryStore(), api: new Api('', server.fetch), openStream: null, navigate: () => {} });
  await session.open();
  const ui = new Ui(localStorage);
  ui.habit = 'gym';
  document.body.replaceChildren();
  const target = document.createElement('div');
  document.body.append(target);
  const panel = mount(HabitPanel, {
    target,
    props: {
      screen: new Screen(session, ui),
      get habit() {
        return session.replica.habits.get('gym')!;
      },
    },
  });
  flushSync();
  // mica's Sheet draws itself at the end of the page, not in the target.
  return { panel, sheet: document.querySelector<HTMLElement>('.habit-panel')! };
}

describe('habit panel key hint', () => {
  it('shows esc beside the close button where there is a keyboard', async () => {
    pointer = true;
    const { panel, sheet } = await open();
    expect(sheet.querySelector('.mica-kbd')?.textContent).toContain('esc');
    unmount(panel);
  });

  it('leaves esc out on a touch screen', async () => {
    pointer = false;
    const { panel, sheet } = await open();
    expect(sheet).not.toBeNull();
    expect(sheet.querySelector('.mica-kbd')).toBeNull();
    unmount(panel);
  });
});
