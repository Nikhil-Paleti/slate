// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { setEveningAt, settingsOf } from '../lib/settings';
import { pick } from '../lib/test/pick';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import Settings from './Settings.svelte';

/** Settings as a phone shows it, every section on one page, unless it's told to be a computer's. */
async function setup({ signOutUrl = 'https://login.example.test/logout' as string | null, phone = true } = {}) {
  const server = fakeServer();
  server.signOutUrl = signOutUrl;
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
  ui.settings = 'tasks';
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Settings, { target, props: { screen, phone } });
  flushSync();
  // The dialog that asks before signing out is at the end of the body, outside target.
  const button = (text: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
  return { session, ui, target, comp, went, button };
}

describe('settings', () => {
  it('shows when his evening starts, empty until he sets it, and clears it', async () => {
    const { session, comp, button } = await setup();
    const day = () => document.querySelector('section[aria-label="Your day"]')!.textContent!;
    expect(day()).toContain("Not set, so Today won't offer");
    expect(button('Clear')).toBeUndefined();
    setEveningAt(session.replica, '21:00');
    flushSync();
    expect(day()).toContain("From then, Today offers to move what's left to tomorrow.");
    button('Clear').click();
    flushSync();
    expect(settingsOf(session.replica).evening_at).toBeNull();
    unmount(comp);
  });

  it('sets how long after closing work is archived, empty until he sets it', async () => {
    const { session, comp, button } = await setup();
    const section = () => document.querySelector<HTMLElement>('section[aria-label="Archive"]')!;
    expect(section().textContent).toContain('Not set, so nothing is archived for you.');
    const input = section().querySelector<HTMLInputElement>('input')!;
    input.value = 'soon';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(section().textContent).toContain('Use a whole number of days');
    expect(settingsOf(session.replica).archive_after_days).toBeNull();
    input.value = '90';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(settingsOf(session.replica).archive_after_days).toBe(90);
    expect(section().textContent).toContain('archived 90 days after they close');
    button('Clear').click();
    flushSync();
    expect(settingsOf(session.replica).archive_after_days).toBeNull();
    unmount(comp);
  });

  it('limits pictures and removes unused ones only once he says so', async () => {
    const { session, comp } = await setup();
    const section = document.querySelector<HTMLElement>('section[aria-label="Pictures"]')!;
    expect(section.textContent).toContain('a picture can be any size');
    expect(section.textContent).toContain('every picture is kept');
    const [size, days] = section.querySelectorAll<HTMLInputElement>('input');
    for (const [input, value] of [[size!, '1'], [days!, '30']] as const) {
      input.value = value;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      input.dispatchEvent(new FocusEvent('blur'));
    }
    flushSync();
    expect(settingsOf(session.replica)).toMatchObject({ file_max_mb: 1, remove_files_after_days: 30 });
    expect(section.textContent).toContain("over 1 MB can't be added");
    expect(section.textContent).toContain('for 30 days is removed for good');
    const big = new Blob([new Uint8Array(1024 * 1024 + 1)], { type: 'image/png' });
    expect(() => session.pictures.add(big)).toThrow('over 1 MB');
    unmount(comp);
  });

  it('opens tasks and notes as a full page until he picks the side bar', async () => {
    const { session, comp } = await setup();
    const row = () => document.querySelector<HTMLElement>('section[aria-label="Tasks and notes"]')!;
    const choice = (text: string) => [...row().querySelectorAll<HTMLElement>('[role="radio"]')].find((b) => b.textContent?.trim() === text)!;
    expect(choice('Full page').getAttribute('aria-checked')).toBe('true');
    choice('Side bar').click();
    flushSync();
    expect(settingsOf(session.replica).open_in).toBe('side');
    expect(choice('Side bar').getAttribute('aria-checked')).toBe('true');
    expect(row().textContent).toContain('The side bar keeps the list beside what you open.');
    unmount(comp);
  });

  it('keeps subtasks folded until he turns that off', async () => {
    const { session, comp } = await setup();
    const toggle = document.querySelector<HTMLElement>('section[aria-label="Tasks and notes"] [role="switch"]')!;
    expect([toggle.getAttribute('aria-label'), toggle.getAttribute('aria-checked')]).toEqual(['Expand subtasks by default', 'false']);
    toggle.click();
    flushSync();
    expect(settingsOf(session.replica).expand_subtasks).toBe(true);
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    unmount(comp);
  });

  it('opens topics and spaces on the canvas until he picks another view', async () => {
    const { session, ui, comp } = await setup();
    const choice = (label: string, text: string) =>
      [...document.querySelectorAll<HTMLElement>(`section[aria-label="Spaces and topics"] [aria-label="${label}"] [role="radio"]`)].find((b) => b.textContent?.trim() === text)!;
    expect(choice('Open topics in', 'Canvas').getAttribute('aria-checked')).toBe('true');
    expect(choice('Open spaces in', 'Canvas').getAttribute('aria-checked')).toBe('true');
    choice('Open topics in', 'List').click();
    choice('Open spaces in', 'List').click();
    flushSync();
    expect(settingsOf(session.replica)).toMatchObject({ topic_view: 'list', space_view: 'tasks' });
    expect(choice('Open topics in', 'List').getAttribute('aria-checked')).toBe('true');
    // Pages opened from here on follow it.
    ui.showTopic('any');
    expect(ui.layout).toBe('list');
    ui.showSpace('any');
    expect(ui.pageTab).toBe('tasks');
    unmount(comp);
  });

  it("keeps the app's theme blue until he picks another color", async () => {
    const { session, comp } = await setup();
    const color = (name: string) => document.querySelector<HTMLElement>(`section[aria-label="Theme"] [role="radio"][aria-label="${name}"]`)!;
    expect(color('Blue').getAttribute('aria-checked')).toBe('true');
    color('Green').click();
    flushSync();
    expect(settingsOf(session.replica).theme_color).toBe('green');
    expect([color('Blue'), color('Green')].map((c) => c.getAttribute('aria-checked'))).toEqual(['false', 'true']);
    unmount(comp);
  });

  it('starts weeks on Monday until he picks another day', async () => {
    const { session, comp } = await setup();
    const trigger = () => document.querySelector<HTMLElement>('section[aria-label="Your day"] [aria-label^="Week starts on"]')!;
    expect(trigger().textContent).toContain('Monday');
    pick(trigger(), 'Sunday');
    flushSync();
    expect(settingsOf(session.replica).week_start).toBe(0);
    expect(trigger().textContent).toContain('Sunday');
    unmount(comp);
  });

  it('turns the device copy off, which reloads into online-only', async () => {
    const { target, comp, went } = await setup();
    const toggle = document.querySelector<HTMLButtonElement>('section[aria-label="This device"] [role="switch"]')!;
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    toggle.click();
    await new Promise((r) => setTimeout(r, 20));
    expect(localStorage.getItem('slate.onlineOnly')).toBe('1');
    expect(went).toEqual([null]);
    unmount(comp);
  });

  it('keeps the device copy on while changes have not synced', async () => {
    const { target, comp, went, session } = await setup();
    session.sync.stop();
    session.replica.edit('task', 'x', { title: 'Offline thing' });
    session.sync.connection = 'offline';
    const toggle = document.querySelector<HTMLButtonElement>('section[aria-label="This device"] [role="switch"]')!;
    toggle.click();
    await new Promise((r) => setTimeout(r, 20));
    flushSync();
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    expect(toggle.disabled).toBe(false);
    expect(document.querySelector('[role="alert"]')?.textContent).toContain('1 change hasn’t synced yet');
    expect(localStorage.getItem('slate.onlineOnly')).toBeNull();
    expect(went).toEqual([]);
    unmount(comp);
  });

  it("asks before signing out, then wipes and goes to the server's sign-out page", async () => {
    const { target, comp, went, button, session } = await setup();
    session.sync.stop();
    button('Sign out').click();
    flushSync();
    expect(document.querySelector('.warn')?.textContent).toContain('wipes slate');
    button('Sign out and wipe').click();
    await new Promise((r) => setTimeout(r, 20));
    expect(went).toEqual(['https://login.example.test/logout']);
    unmount(comp);
  });

  it('shows no Sign out when the server names no sign-out page', async () => {
    const { comp, button } = await setup({ signOutUrl: null });
    expect(button('Sign out')).toBeUndefined();
    unmount(comp);
  });

  it('has the section names on the left on a computer, and shows the one he picks', async () => {
    const { ui, comp, target } = await setup({ phone: false });
    const names = () => [...target.querySelectorAll<HTMLButtonElement>('nav[aria-label="Sections"] button')];
    const showing = () => [...target.querySelectorAll('section')].map((s) => s.getAttribute('aria-label'));
    expect(names().map((b) => b.textContent!.trim())).toEqual(['Tasks and notes', 'Spaces and topics', 'Your day', 'Theme', 'Archive', 'Pictures', 'This device']);
    expect(showing()).toEqual(['Tasks and notes']);
    names()[2]!.click();
    flushSync();
    expect([ui.settings, ...showing()]).toEqual(['day', 'Your day']);
    expect(names().filter((b) => b.getAttribute('aria-current')).map((b) => b.textContent!.trim())).toEqual(['Your day']);
    unmount(comp);
  });

  it('shows every section on a phone, with no list of them', async () => {
    const { comp, target } = await setup();
    expect(target.querySelector('nav')).toBeNull();
    expect([...target.querySelectorAll('section')].map((s) => s.getAttribute('aria-label'))).toEqual(['Tasks and notes', 'Spaces and topics', 'Your day', 'Theme', 'Archive', 'Pictures', 'This device']);
    unmount(comp);
  });

  it('goes back from the button in its header', async () => {
    const { ui, comp, target } = await setup();
    target.querySelector<HTMLButtonElement>('[aria-label="Back"]')!.click();
    expect(ui.settings).toBeNull();
    unmount(comp);
  });
});
