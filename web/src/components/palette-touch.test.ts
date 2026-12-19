// @vitest-environment happy-dom
// The palette on a touch screen: no keyboard, so no key hints.
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import CommandPalette from './CommandPalette.svelte';

vi.mock('../lib/keyboard.svelte', () => ({ keyHint: () => undefined, hasPointer: () => false }));

describe('palette on a touch screen', () => {
  it('leaves out the row of key hints under the results', async () => {
    const server = fakeServer();
    let t = 1000;
    for (const [field, value] of Object.entries({ name: 'Personal', key: 'PER', position: 'a' }))
      server.add({ entity: 'space', id: 'p', field, value, hlc: hlc(t++) });
    for (const [field, value] of Object.entries({ space_id: 'p', title: 'Renew passport', number: 3 }))
      server.add({ entity: 'task', id: 'i1', field, value, hlc: hlc(t++) });
    localStorage.clear();
    const session = new Session({ storage: localStorage, store: new MemoryStore(), api: new Api('', server.fetch), openStream: null, navigate: () => {} });
    await session.open();
    const ui = new Ui(localStorage);
    ui.space = 'p';
    ui.palette = true;
    document.body.replaceChildren();
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(CommandPalette, { target, props: { screen: new Screen(session, ui) } });
    flushSync();
    const input = document.querySelector<HTMLInputElement>('input')!;
    input.value = 'passport';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(document.querySelector('[role="option"]')?.textContent).toContain('Renew passport');
    expect(document.querySelector('.mica-command-palette-footer.hints')).toBeNull();
    // Nor a key beside a command ("Create task C").
    input.value = 'create';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(document.querySelector('[role="option"]')?.textContent).toContain('Create task');
    expect(document.querySelector('[role="option"] .mica-kbd')).toBeNull();
    unmount(comp);
  });
});
