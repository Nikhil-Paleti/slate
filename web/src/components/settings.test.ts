// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import Settings from './Settings.svelte';

async function setup() {
  const server = fakeServer();
  localStorage.clear();
  const went: (string | null)[] = [];
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: (url) => went.push(url),
  });
  await session.open();
  const ui = new Ui(localStorage);
  ui.settings = true;
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Settings, { target, props: { screen } });
  flushSync();
  const button = (text: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
  return { session, ui, target, comp, went, button };
}

describe('settings', () => {
  it('turns the device copy off, which reloads into online-only', async () => {
    const { target, comp, went } = await setup();
    const toggle = target.querySelector<HTMLInputElement>('input[role="switch"]')!;
    expect(toggle.checked).toBe(true);
    toggle.checked = false;
    toggle.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise((r) => setTimeout(r, 20));
    expect(localStorage.getItem('slate.onlineOnly')).toBe('1');
    expect(went).toEqual([null]);
    unmount(comp);
  });

  it('keeps the device copy on while changes have not synced', async () => {
    const { target, comp, went, session } = await setup();
    session.sync.stop();
    session.replica.edit('issue', 'x', { space_id: 'space-work', title: 'Offline thing' });
    session.sync.connection = 'offline';
    const toggle = target.querySelector<HTMLInputElement>('input[role="switch"]')!;
    toggle.checked = false;
    toggle.dispatchEvent(new Event('change', { bubbles: true }));
    await new Promise((r) => setTimeout(r, 20));
    flushSync();
    expect(toggle.checked).toBe(true);
    expect(toggle.disabled).toBe(false);
    expect(target.querySelector('[role="alert"]')?.textContent).toContain('2 changes haven’t synced yet');
    expect(localStorage.getItem('slate.onlineOnly')).toBeNull();
    expect(went).toEqual([]);
    unmount(comp);
  });

  it('asks before signing out, then wipes and goes to tessera', async () => {
    const { target, comp, went, button, session } = await setup();
    session.sync.stop();
    button('Sign out').click();
    flushSync();
    expect(target.querySelector('.warn')?.textContent).toContain('wipes slate');
    button('Sign out and wipe').click();
    await new Promise((r) => setTimeout(r, 20));
    expect(went).toEqual(['https://tessera.nikhilpaleti.com/']);
    unmount(comp);
  });

  it('closes on Escape', async () => {
    const { ui, comp, target } = await setup();
    target.querySelector('dialog')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();
    await new Promise((r) => setTimeout(r, 0));
    expect(ui.settings).toBe(false);
    unmount(comp);
  });

  it('closes on Done', async () => {
    const { ui, comp, button } = await setup();
    button('Done').click();
    flushSync();
    await new Promise((r) => setTimeout(r, 0));
    expect(ui.settings).toBe(false);
    unmount(comp);
  });
});
