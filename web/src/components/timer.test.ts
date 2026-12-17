// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { startTimer } from '../lib/time';
import { Ui } from '../lib/ui.svelte';
import TaskList from './TaskList.svelte';
import Sidebar from './Sidebar.svelte';

const HOUR = 3_600_000;

async function screen() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('task', 'i1', { space_id: 'w', title: 'Fix flaky test', number: 45, position: 'a' });
  put('task', 'i2', { space_id: 'w', title: 'Write docs', number: 46, position: 'b' });
  const end = Date.now() - HOUR;
  put('timeentry', 'e1', { task_id: 'i1', ended_at: end, started_at: end - 90 * 60_000 });
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  return new Screen(session, new Ui(localStorage));
}

describe('the running timer', () => {
  it('shows time on rows and the running timer in the sidebar', async () => {
    const s = await screen();
    const target = document.createElement('div');
    document.body.append(target);
    const side = mount(Sidebar, { target, props: { screen: s } });
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    expect(target.querySelector('[data-task="i1"] [aria-label="1h 30m tracked"]')?.textContent?.trim()).toBe('1h 30m');
    expect(target.querySelector('[data-task="i2"] [aria-label$="tracked"]')).toBeNull();
    expect(target.querySelector('[aria-label^="Timer running"]')).toBeNull();

    startTimer(s.session.replica, 'i2', Date.now());
    flushSync();
    const timer = target.querySelector('[aria-label="Timer running on WRK-46"]')!;
    expect(timer.textContent).toContain('Write docs');
    expect(timer.textContent).toMatch(/0:0\d/);
    expect(target.querySelector('[data-task="i2"] [aria-label="0m tracked, timer running"]')).not.toBeNull();

    timer.querySelector<HTMLButtonElement>('.mica-timer-bar-what')!.click();
    expect(s.ui.open).toBe('i2');

    target.querySelector<HTMLButtonElement>('[aria-label="Stop timer"]')!.click();
    flushSync();
    expect(s.running).toBeNull();
    expect(target.querySelector('[aria-label^="Timer running"]')).toBeNull();
    unmount(list);
    unmount(side);
  });

  it('starts and stops a timer from the play button on a row', async () => {
    const s = await screen();
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    const play = (key: string) => target.querySelector<HTMLButtonElement>(`[aria-label="Timer for ${key}"]`)!;
    play('WRK-46').click();
    flushSync();
    expect(s.running?.task_id).toBe('i2');
    expect(play('WRK-46').getAttribute('aria-pressed')).toBe('true');
    expect(s.ui.open).toBeNull();

    play('WRK-45').click();
    flushSync();
    expect(s.running?.task_id).toBe('i1');
    expect(play('WRK-46').getAttribute('aria-pressed')).toBe('true');
    expect(s.timers.length).toBe(2);

    play('WRK-45').click();
    flushSync();
    expect(s.running?.task_id).toBe('i2');
    play('WRK-46').click();
    flushSync();
    expect(s.running).toBeNull();
    unmount(list);
  });
});
