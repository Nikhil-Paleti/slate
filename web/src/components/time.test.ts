// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { entriesOf, runningEntry } from '../lib/time';
import { Ui } from '../lib/ui.svelte';
import IssuePanel from './IssuePanel.svelte';

const HOUR = 3_600_000;
const at = (day: string, clock: string) => new Date(`${day}T${clock}:00`).getTime();

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'issue' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil');
    }
  };
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
  put('issue', 'i1', { space_id: 'p', title: 'Taxes', priority: 0, number: 1 });
  put('issue', 'i2', { space_id: 'p', title: 'Receipts', priority: 0, number: 2, parent_id: 'i1' });
  const end = Date.now() - 2 * HOUR;
  put('timeentry', 'e1', { issue_id: 'i1', note: 'forms', ended_at: end, started_at: end - HOUR });
  put('timeentry', 'e2', { issue_id: 'i2', ended_at: end, started_at: end - HOUR / 2 });
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const screen = new Screen(session, new Ui(localStorage));
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(IssuePanel, { target, props: { screen, issue: session.replica.issues.get('i1')! } });
  flushSync();
  const entries = () => entriesOf(session.replica.timeentries.values(), 'i1');
  return { session, screen, target, comp, entries };
}

const button = (target: HTMLElement, text: string) =>
  [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim().startsWith(text))!;

function fill(target: HTMLElement, label: string, value: string) {
  const input = target.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

function submit(target: HTMLElement) {
  target.querySelector('form.form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
  flushSync();
}

describe('time in the issue panel', () => {
  it('shows its time, with sub-issues added', async () => {
    const { target, comp } = await setup();
    const head = target.querySelector('.time .subhead')!.textContent!;
    expect(head).toContain('1h 00m');
    expect(head).toContain('1h 30m with sub-issues');
    expect(target.querySelector('.time .entry')!.textContent).toContain('forms');
    unmount(comp);
  });

  it('starts and stops the timer', async () => {
    const { target, session, comp, entries } = await setup();
    button(target, 'Start timer').click();
    flushSync();
    const run = runningEntry(session.replica.timeentries.values());
    expect(run?.issue_id).toBe('i1');
    expect(button(target, 'Stop').textContent).toMatch(/Stop\s+0:0\d/);
    button(target, 'Stop').click();
    flushSync();
    expect(runningEntry(session.replica.timeentries.values())).toBeNull();
    expect(entries()).toHaveLength(2);
    expect(button(target, 'Start timer')).toBeTruthy();
    unmount(comp);
  });

  it('adds time after the fact and refuses a backwards span', async () => {
    const { target, comp, entries } = await setup();
    button(target, 'Add time').click();
    flushSync();
    fill(target, 'Day', '2026-12-01');
    fill(target, 'Start', '09:00');
    fill(target, 'End', '10:30');
    fill(target, 'Note', 'call');
    submit(target);
    const added = entries().find((e) => e.note === 'call')!;
    expect([added.started_at, added.ended_at]).toEqual([at('2026-12-01', '09:00'), at('2026-12-01', '10:30')]);
    expect(target.querySelector('form.form')).toBeNull();

    button(target, 'Add time').click();
    flushSync();
    fill(target, 'Day', '2099-01-01');
    submit(target);
    expect(target.querySelector('[role="alert"]')!.textContent).toBe("It can't end in the future.");
    unmount(comp);
  });

  it('fixes and removes an entry, with undo', async () => {
    const { target, session, screen, comp, entries } = await setup();
    target.querySelector<HTMLButtonElement>('.time .entry')!.click();
    flushSync();
    fill(target, 'Note', 'tax forms');
    submit(target);
    expect(session.replica.timeentries.get('e1')!.note).toBe('tax forms');

    target.querySelector<HTMLButtonElement>('.time .entry')!.click();
    flushSync();
    button(target, 'Remove').click();
    flushSync();
    expect(entries()).toHaveLength(0);
    expect(screen.ui.toast?.text).toBe('Removed 1h 00m of time');
    screen.ui.toast!.undo!();
    flushSync();
    expect(entries()).toHaveLength(1);
    unmount(comp);
  });
});
