// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { entriesOf, localParts, runningEntries } from '../lib/time';
import { Ui } from '../lib/ui.svelte';
import TaskPanel from './TaskPanel.svelte';
import { lastToast } from '../lib/test/toast';

const HOUR = 3_600_000;
const at = (day: string, clock: string) => new Date(`${day}T${clock}:00`).getTime();

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil');
    }
  };
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
  put('task', 'i1', { space_id: 'p', title: 'Taxes', priority: 0, number: 1, estimate: 60 });
  put('task', 'i2', { space_id: 'p', title: 'Receipts', priority: 0, number: 2, parent_id: 'i1' });
  const end = Date.now() - 2 * HOUR;
  put('timeentry', 'e1', { task_id: 'i1', note: 'forms', ended_at: end, started_at: end - HOUR });
  put('timeentry', 'e2', { task_id: 'i2', ended_at: end, started_at: end - HOUR / 2 });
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
  const comp = mount(TaskPanel, { target, props: { screen, task: session.replica.tasks.get('i1')! } });
  flushSync();
  const entries = () => entriesOf(session.replica.timeentries.values(), 'i1');
  // mica's Sheet draws itself at the end of the page, not in the target.
  return { session, screen, target: document.querySelector<HTMLElement>('.task-panel')!, comp, entries };
}

const button = (target: HTMLElement, text: string) =>
  [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim().startsWith(text))!;

/** Types into a field found by its name, then leaves it, as a person would. */
function fill(target: HTMLElement, label: string, value: string) {
  const named = target.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`);
  const labelled = [...target.querySelectorAll('label')].find((l) => l.textContent?.trim() === label);
  const input = named ?? (document.getElementById(labelled!.htmlFor) as HTMLInputElement);
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.dispatchEvent(new Event('blur'));
  flushSync();
}

/** Picks a day in a mica DateField, moving month by month to it. */
function pickDay(target: HTMLElement, label: string, iso: string) {
  target.querySelector<HTMLButtonElement>(`button[aria-label^="${label}"]`)!.click();
  flushSync();
  const day = (d: string) => document.querySelector<HTMLElement>(`.mica-date-field-day[data-value="${d}"]:not([data-outside-month])`);
  for (let i = 0; i < 24 && !day(iso); i++) {
    const shown = document.querySelector<HTMLElement>('.mica-date-field-day[data-value]:not([data-outside-month])')!.dataset.value!;
    document.querySelector<HTMLButtonElement>(`[aria-label="${shown < iso ? 'Next' : 'Previous'} month"]`)!.click();
    flushSync();
  }
  day(iso)!.click();
  flushSync();
}

/** Types a 24-hour "HH:MM" into a mica TimeField's hour, minute and AM/PM parts, as a person would. */
function setTime(target: HTMLElement, label: string, hhmm: string) {
  const group = target.querySelector<HTMLElement>(`[role="group"][aria-label="${label}"]`)!;
  const [hour, minute, period] = [...group.querySelectorAll<HTMLElement>('[role="spinbutton"]')];
  const [h, m] = hhmm.split(':').map(Number) as [number, number];
  const type = (el: HTMLElement, keys: string) => {
    el.focus();
    for (const key of keys) el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    flushSync();
  };
  type(hour!, String(h % 12 || 12).padStart(2, '0'));
  type(minute!, String(m).padStart(2, '0'));
  type(period!, h < 12 ? 'a' : 'p');
}

function submit(target: HTMLElement) {
  target.querySelector('form.form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
  flushSync();
}

describe('time in the task panel', () => {
  it('shows its time, with subtasks added', async () => {
    const { target, comp } = await setup();
    const head = target.querySelector('.time .mica-subhead')!.textContent!;
    expect(head).toContain('1h 00m');
    expect(head).toContain('1h 30m with subtasks');
    // An hour's estimate, an hour and a half with subtasks: half an hour over.
    const bar = target.querySelector<HTMLElement>('.time .mica-estimate-bar')!;
    expect(bar.textContent).toContain('1h 30m / 1h');
    expect(bar.getAttribute('aria-valuetext')).toMatch(/30m over/);
    expect(target.querySelector('.time .entry')!.textContent).toContain('forms');
    unmount(comp);
  });

  it('says AM or PM once when both ends share it', async () => {
    const { target, comp, session } = await setup();
    session.replica.edit('timeentry', 'e1', {
      started_at: new Date(2026, 0, 5, 14, 30).getTime(),
      ended_at: new Date(2026, 0, 5, 16, 0).getTime(),
    });
    flushSync();
    const row = target.querySelector('.time .entry')!.textContent!.replace(/\s+/g, ' ');
    expect(row).toContain('2:30 – 4:00 PM');
    unmount(comp);
  });

  it("marks an agent's time and says how much of the total it is", async () => {
    const { target, comp, session } = await setup();
    const end = Date.now() - 5 * HOUR;
    let t = 5000;
    // The server names the agent whose tool call made it.
    for (const [field, value] of Object.entries({ task_id: 'i1', ended_at: end, started_at: end - HOUR / 4, agent: 'Claude' })) {
      session.replica.applyRemote({ entity: 'timeentry', id: 'e9', field, value, hlc: hlc(t++), seq: t, author: 'Nikhil', agent: 'Claude' }, true);
    }
    flushSync();
    expect(session.replica.timeentries.get('e9')!.agent).toBe('Claude');
    expect(session.replica.timeentries.get('e1')!.agent).toBeNull();
    // Its own field isn't an edit to undo.
    expect(session.replica.agentEdits.has('timeentry/e9/agent')).toBe(false);
    const head = target.querySelector('.time .mica-subhead')!.textContent!;
    expect(head).toContain('1h 15m');
    expect(head).toContain('1h 15m · 15m by agents');
    const rows = [...target.querySelectorAll('.time .entry')];
    expect(rows.filter((r) => r.textContent!.includes('Claude'))).toHaveLength(1);
    unmount(comp);
  });

  it('starts and stops the timer', async () => {
    const { target, session, comp, entries } = await setup();
    button(target, 'Start timer').click();
    flushSync();
    const run = runningEntries(session.replica.timeentries.values())[0];
    expect(run?.task_id).toBe('i1');
    expect(button(target, 'Stop').textContent).toMatch(/Stop\s+0:0\d/);
    button(target, 'Stop').click();
    flushSync();
    expect(runningEntries(session.replica.timeentries.values())).toEqual([]);
    expect(entries()).toHaveLength(2);
    expect(button(target, 'Start timer')).toBeTruthy();
    unmount(comp);
  });

  it('adds time after the fact and refuses a backwards span', async () => {
    const { target, comp, entries } = await setup();
    button(target, 'Add time').click();
    flushSync();
    const day = localParts(Date.now() - 40 * 86_400_000)[0];
    pickDay(target, 'Day', day);
    setTime(target, 'Start', '09:00');
    setTime(target, 'End', '10:30');
    fill(target, 'Note', 'call');
    submit(target);
    const added = entries().find((e) => e.note === 'call')!;
    expect([added.started_at, added.ended_at]).toEqual([at(day, '09:00'), at(day, '10:30')]);
    expect(target.querySelector('form.form')).toBeNull();

    // An end before the start runs into the next day: from today, that's tomorrow.
    button(target, 'Add time').click();
    flushSync();
    setTime(target, 'Start', '23:00');
    setTime(target, 'End', '01:00');
    submit(target);
    expect(target.querySelector('[role="alert"]')!.textContent).toBe("It can't end in the future.");
    unmount(comp);
  });

  it('fixes and removes an entry, with undo', async () => {
    const { target, session, screen, comp, entries } = await setup();
    target.querySelector<HTMLButtonElement>('.time .entry .open')!.click();
    flushSync();
    fill(target, 'Note', 'tax forms');
    submit(target);
    expect(session.replica.timeentries.get('e1')!.note).toBe('tax forms');

    target.querySelector<HTMLButtonElement>('.time .entry .open')!.click();
    flushSync();
    button(target, 'Remove').click();
    flushSync();
    expect(entries()).toHaveLength(0);
    expect(lastToast()?.text).toBe('Removed 1h 00m of time');
    lastToast()!.undo!();
    flushSync();
    expect(entries()).toHaveLength(1);
    unmount(comp);
  });
});
