// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import type { HourRow, Review } from '../lib/look-back';
import { addDays } from '../lib/habits';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import ReviewPage from './ReviewPage.svelte';

const HOUR = 3_600_000;
/** A Wednesday, late in the morning. */
const NOW = new Date(2026, 4, 13, 11);
const at = (day: number, hour: number) => new Date(2026, 4, day, hour).getTime();
const counts = (h?: number, n = 1) => Array.from({ length: 24 }, (_, i) => (i + 4 === h ? n : 0));

/** A week of made-up work: days from the 7th to the 13th. */
function full(from: string): Review {
  const rows: HourRow[] = Array.from({ length: 7 }, (_, n) => ({
    day: addDays(from, n),
    days: 1,
    done: n === 1 ? 2 : 0,
    time_ms: n === 1 ? 2 * HOUR : 0,
    you: { created: counts(), updated: counts(n === 1 ? 21 : undefined, 4), finished: counts(n === 1 ? 22 : undefined, 2) },
    agents: { created: counts(n === 2 ? 9 : undefined), updated: counts(), finished: counts() },
  }));
  const busy = { changes: 12, row: 1, from: 20, to: 23, share: 50 };
  const none = { all: null, created: null, updated: null, finished: null };
  const gate = { id: 'gate', title: 'Rehang the gate', closed_at: at(8, 22) };
  return {
    from,
    to: addDays(from, 6),
    done: 2,
    done_by_agents: 1,
    done_untimed: 1,
    canceled: 0,
    topics_finished: 0,
    time_ms: 2 * HOUR,
    previous: { from: '2026-04-30', to: '2026-05-06', done: 5, time_ms: HOUR, plans: null },
    spaces: [
      {
        space: { id: 'home', name: 'Home' },
        done: 2,
        time_ms: 2 * HOUR,
        topics: [
          {
            topic: { id: 'shed', name: 'Build a shed', finished_at: null },
            done: [
              { ...gate, time_ms: HOUR },
              { id: 'tap', title: 'Fix the tap', closed_at: at(8, 21), time_ms: 0, agent: 'Codex' },
            ],
            worked_on: [{ id: 'roof', title: 'Cut the roof', closed_at: null, time_ms: HOUR }],
            canceled: 0,
            time_ms: 2 * HOUR,
          },
        ],
      },
    ],
    estimates: { tasks: 1, estimate: 45, time_ms: HOUR, furthest_off: [{ ...gate, estimate: 45, time_ms: HOUR }] },
    plans: { from, planned: 4, kept: 3 },
    slipped: [{ ...gate, first_planned: '2026-05-04', planned: '2026-05-08', days_late: 4, moves: 2 }],
    hours: { by: 'day', first_hour: 4, rows, busiest: { both: { ...none, all: { ...busy, changes: 13 } }, you: { ...none, all: busy }, agents: none } },
    agents: [{ name: 'Codex', created: 1, updated: 0, finished: 1 }],
    changes_since: at(1, 0),
  };
}

/** The same days with nothing in them, on the day slate began to keep changes. */
function empty(from: string): Review {
  const r = full(from);
  for (const row of r.hours.rows) Object.assign(row, { done: 0, time_ms: 0, you: { created: counts(), updated: counts(), finished: counts() } });
  r.hours.busiest.you.all = null;
  r.hours.busiest.both.all = null;
  const nothing = { done: 0, done_by_agents: 0, done_untimed: 0, time_ms: 0, previous: null, spaces: [], estimates: null, plans: null, slipped: [], agents: [] };
  return { ...r, ...nothing, changes_since: at(13, 9) };
}

async function setup(review: ((from: string) => Review) | null) {
  vi.useFakeTimers({ now: NOW, toFake: ['Date'] });
  const server = fakeServer();
  let last = '';
  const answer = (make: (from: string) => Review) => (q: URLSearchParams) => {
    last = q.toString();
    return make(q.get('from') ?? '');
  };
  server.review = review && answer(review);
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  session.sync.stop();
  session.replica.edit('task', 'gate', { title: 'Rehang the gate', status: 'done' });
  const ui = new Ui(localStorage);
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(ReviewPage, { target, props: { screen } });
  const settle = async () => {
    for (let n = 0; n < 5; n++) await new Promise((done) => setTimeout(done, 0));
    flushSync();
  };
  flushSync();
  await settle();
  return { server, session, ui, target, settle, answer, asked: () => last, close: () => unmount(comp) };
}

const button = (target: HTMLElement, text: string) =>
  [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.trim() === text)!;
const words = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ');

afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = '';
});

describe('the Review page', () => {
  it('opens on the past 7 days, beside the 7 before', async () => {
    const { target, asked, close } = await setup(full);
    expect(asked()).toContain('from=2026-05-07&to=2026-05-13&before=2026-04-30');
    const text = words(target);
    expect(text).toContain('May 7 to May 13');
    expect(text).toMatch(/Tasks finished 2 .*3 less than the 7 days before 1 by you, 1 by agents/);
    expect(text).toMatch(/Time spent 2h 00m .*1h 00m more than the 7 days before 1 of the 2 finished have no time added/);
    expect(text).toMatch(/33% over .*1h 00m spent, 45m estimated/);
    expect(text).toContain('3 of 4');
    expect(text).toContain('Planned for Mon, May 4, done Fri, May 8');
    expect(text).toContain('Moved 2 times');
    expect(text).toMatch(/Codex 1 created *0 updated *1 finished/);
    close();
  });

  it('says when he works, both together and apart', async () => {
    const { target, close } = await setup(full);
    const square = (at: string) => target.querySelector<HTMLElement>(`[data-at="${at}"]`)!;
    expect(words(target)).toContain('You and your agents were busiest on Friday, and between 8 PM and 11 PM: 50% of 13 changes');
    expect(square('1-17').getAttribute('aria-label')).toContain('4 updated');
    expect(square('2-5').getAttribute('aria-label')).toContain('1 created');
    button(target, 'You').click();
    flushSync();
    expect(words(target)).toContain('You were busiest on Friday, and between 8 PM and 11 PM: 50% of 12 changes');
    expect(square('2-5').dataset.step).toBeUndefined();
    button(target, 'Agents').click();
    flushSync();
    expect(square('1-17').dataset.step).toBeUndefined();
    expect(square('2-5').getAttribute('aria-label')).toContain('1 created');
    expect(words(target)).toContain('Too few changes here');
    close();
  });

  it('shows a topic’s tasks when it’s pressed, and opens one', async () => {
    const { target, ui, close } = await setup(full);
    const row = (name: string) => [...target.querySelectorAll<HTMLElement>('li')].find((li) => words(li).includes(name));
    expect(row('Cut the roof')).toBeUndefined();
    button(target, 'Build a shed').click();
    flushSync();
    expect(words(row('Cut the roof')!)).toContain('Not finished');
    expect(words(row('Fix the tap')!)).toContain('Codex');
    button(target, 'Rehang the gate').click();
    flushSync();
    expect(ui.open).toBe('gate');
    close();
  });

  it('asks again for other days, and when something syncs', async () => {
    const { server, session, target, settle, asked, close } = await setup(full);
    button(target, 'This week').click();
    await settle();
    expect(asked()).toContain('from=2026-05-11&to=2026-05-13&before=2026-05-04');
    expect(words(target)).toContain('than the same days last week');
    const before = server.requests.length;
    session.replica.setCursor(session.replica.cursor + 1);
    await settle();
    expect(server.requests.length).toBe(before + 1);
    close();
  });

  it('says plainly what isn’t known yet', async () => {
    const { target, close } = await setup(empty);
    const text = words(target);
    expect(text).toMatch(/Tasks finished 0 None in these days/);
    expect(text.match(/Not yet/g)).toHaveLength(2);
    expect(text).toContain('slate keeps planned days since May 13');
    expect(text).toContain('slate keeps updates since May 13');
    expect(text).toContain('Nothing finished in these days');
    expect(text).toContain('Nothing slipped that far.');
    expect(text).toContain('No agent changed anything');
    expect(text).not.toMatch(/NaN|undefined|than/);
    close();
  });

  it('needs the server, and tries again', async () => {
    const { server, target, settle, answer, close } = await setup(null);
    server.status = 503;
    expect(words(target)).toContain('Review needs a connection');
    server.status = null;
    server.review = answer(full);
    button(target, 'Try again').click();
    await settle();
    expect(words(target)).toContain('Rehang the gate');
    close();
  });
});
