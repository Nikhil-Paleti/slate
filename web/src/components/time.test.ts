// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { entriesOf, localParts } from '../lib/time';
import { Ui } from '../lib/ui.svelte';
import TaskPage from './TaskPage.svelte';
import { lastToast } from '../lib/test/toast';

const HOUR = 3_600_000;
const at = (day: string, clock: string) => new Date(`${day}T${clock}:00`).getTime();

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil');
    }
  };
  put('task', 'i1', { title: 'Taxes', priority: 0, old_id: 'PER-1', estimate: 45, status: 'todo' });
  const end = Date.now() - 2 * HOUR;
  put('timeentry', 'e1', { task_id: 'i1', note: 'forms', ended_at: end, started_at: end - HOUR });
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
  const comp = mount(TaskPage, {
    target,
    props: {
      place: null,
      onstep: () => {},
      screen,
      get task() {
        return session.replica.tasks.get('i1')!;
      },
    },
  });
  flushSync();
  const entries = () => entriesOf(session.replica.timeentries.values(), 'i1');
  // mica's Sheet draws itself at the end of the page, not in the target.
  const panel = document.querySelector<HTMLElement>('.task-page')!;
  const row = () => panel.querySelector<HTMLButtonElement>('[data-row="spent"] button');
  /** Unfolds the time on it. */
  row()!.click();
  flushSync();
  return { session, screen, target: panel, comp, entries, row };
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
  it('has nothing to start or stop', async () => {
    const { target, comp } = await setup();
    expect(target.querySelector('.time')!.textContent).not.toMatch(/start|stop|timer/i);
    unmount(comp);
  });

  it('shows its time against its estimate', async () => {
    const { target, comp, row } = await setup();
    expect(row()!.textContent!.trim()).toBe('1h 00m spent');
    expect(row()!.getAttribute('aria-expanded')).toBe('true');
    // Three quarters of an hour's estimate and an hour of work: 15 minutes over.
    const bar = target.querySelector<HTMLElement>('.time .mica-estimate-bar')!;
    expect(bar.textContent).toContain('1h / 45m');
    expect(bar.getAttribute('aria-valuetext')).toMatch(/15m over/);
    expect(target.querySelector('.time .entry')!.textContent).toContain('forms');
    unmount(comp);
  });

  it('folds, and offers the first time on it under its estimate', async () => {
    const { target, comp, session, entries, row } = await setup();
    const word = () => target.querySelector<HTMLButtonElement>('[data-row="estimate"] .mica-list-row-description button');
    row()!.click();
    flushSync();
    expect(target.querySelector('.time')).toBeNull();
    expect(word()).toBeNull();
    session.replica.edit('timeentry', 'e1', { deleted: true });
    flushSync();
    expect(row()).toBeNull();
    expect(word()!.textContent!.trim()).toBe('Add time spent');
    word()!.click();
    // The form opens where he pressed, with the keys in it.
    await vi.waitFor(() => expect(target.querySelector('form.form')!.contains(document.activeElement)).toBe(true));
    expect(row()!.textContent!.trim()).toBe('Time spent');
    button(target, 'Cancel').click();
    await vi.waitFor(() => expect(document.activeElement).toBe(word()));
    expect(row()).toBeNull();
    expect(entries()).toHaveLength(0);
    // Open work with no estimate asks for that first; finished work needs none.
    session.replica.edit('task', 'i1', { estimate: null });
    flushSync();
    expect(word()).toBeNull();
    session.replica.edit('task', 'i1', { status: 'done' });
    flushSync();
    expect(word()).not.toBeNull();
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
    const { target, comp, session, row } = await setup();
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
    expect(row()!.textContent!.trim()).toBe('1h 15m spent · 15m by agents');
    const rows = [...target.querySelectorAll('.time .entry')];
    expect(rows.filter((r) => r.textContent!.includes('Claude'))).toHaveLength(1);
    unmount(comp);
  });

  it('adds time after the fact and refuses a backwards span', async () => {
    const { target, comp, entries } = await setup();
    button(target, 'Add time').click();
    flushSync();
    const day = localParts(Date.now() - 40 * 86_400_000)[0];
    pickDay(target.querySelector('form.form')!, 'Day', day);
    setTime(target, 'Start', '09:00');
    setTime(target, 'End', '10:30');
    fill(target, 'Note', 'call');
    submit(target);
    const added = entries().find((e) => e.note === 'call')!;
    expect([added.started_at, added.ended_at]).toEqual([at(day, '09:00'), at(day, '10:30')]);
    expect(target.querySelector('form.form')).toBeNull();
    expect(lastToast()?.text).toBe('Added 1h 30m');
    lastToast()!.undo!();
    expect(entries().some((e) => e.note === 'call')).toBe(false);

    // An end before the start runs into the next day: from today, that's tomorrow.
    button(target, 'Add time').click();
    flushSync();
    setTime(target, 'Start', '23:00');
    setTime(target, 'End', '01:00');
    submit(target);
    expect(target.querySelector('[role="alert"]')!.textContent).toBe("It can't end in the future.");
    unmount(comp);
  });

  it('keeps what is typed in the form when the task changes', async () => {
    const { target, session, comp } = await setup();
    button(target, 'Add time').click();
    flushSync();
    fill(target, 'Note', 'call');
    session.replica.edit('task', 'i1', { title: 'Taxes, again' });
    flushSync();
    expect(target.querySelector('form.form')).not.toBeNull();
    expect([...target.querySelectorAll<HTMLInputElement>('form.form input')].some((i) => i.value === 'call')).toBe(true);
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
