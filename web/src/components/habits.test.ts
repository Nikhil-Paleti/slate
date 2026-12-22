// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { addDays, habitDay, nextHue } from '../lib/habits';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { pick } from '../lib/test/pick';
import type { Entity } from '../lib/types';
import { Ui } from '../lib/ui.svelte';
import HabitsPage from './HabitsPage.svelte';
import { lastToast } from '../lib/test/toast';

const names = (target: HTMLElement) => [...target.querySelectorAll('.habit .mica-row-open-text')].map((n) => n.textContent?.trim());

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: Entity, id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  const today = habitDay();
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
  put('habit', 'read', { space_id: 'p', name: 'Read', schedule: { every: 'day' }, target: 1, starts: addDays(today, -3), position: 'a' });
  put('habit', 'water', { space_id: 'p', name: 'Water', schedule: { every: 'day' }, target: 8, starts: today, position: 'b' });
  put('habit', 'old', { space_id: 'p', name: 'Old one', archived: true, position: 'c' });
  for (const n of [1, 2, 3]) {
    const d = addDays(today, -n);
    put('checkin', `read_${d.replaceAll('-', '')}`, { habit_id: 'read', date: d, count: 1 });
  }
  localStorage.clear();
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  const ui = new Ui(localStorage);
  ui.showHabits();
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(HabitsPage, { target, props: { screen } });
  flushSync();
  /** A mica TextField's input, found by its visible label. */
  const field = (label: string) => {
    const l = [...document.querySelectorAll('label')].find((n) => n.textContent?.trim() === label);
    return (l ? document.getElementById(l.htmlFor) : null) as HTMLInputElement | null;
  };
  const row = (name: string) => [...target.querySelectorAll('.habit')].find((li) => li.textContent?.includes(name))!;
  return { session, ui, target, comp, row, field, today };
}

describe('habits page', () => {
  it('shows live habits with streaks and ticks today', async () => {
    const { target, session, ui, comp, row, today } = await setup();
    expect(names(target)).toEqual(['Read', 'Water']);
    expect(row('Read').querySelector('.streak')!.textContent).toBe('3 days');

    row('Read').querySelector<HTMLButtonElement>('.ring')!.click();
    flushSync();
    expect(row('Read').querySelector('.streak')!.textContent).toBe('4 days');
    expect(session.replica.checkins.get(`read_${today.replaceAll('-', '')}`)!.count).toBe(1);

    const water = row('Water').querySelector<HTMLButtonElement>('.ring')!;
    water.click();
    water.click();
    flushSync();
    expect(row('Water').textContent).toContain('2 of 8 today');

    row('Water').querySelector<HTMLButtonElement>('.mica-row-open-text')!.click();
    expect(ui.habit).toBe('water');
    unmount(comp);
  });

  it("shows each habit's chip and skips on a right-click", async () => {
    const { target, session, comp, row, today } = await setup();
    session.replica.edit('habit', 'read', { icon: 'book', color: 'blue' });
    flushSync();
    expect(row('Read').querySelector('.mica-icon-chip svg')).not.toBeNull();
    expect(row('Water').querySelector('.mica-icon-chip')!.textContent!.trim()).toBe('W');

    row('Water').querySelector<HTMLElement>('.ring')!.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    flushSync();
    expect(session.replica.checkins.get(`water_${today.replaceAll('-', '')}`)!.skipped).toBe(true);
    expect(row('Water').textContent).toContain('skipped today');
    unmount(comp);
  });

  it('fills in another day picked on the strip', async () => {
    const { target, session, comp, row, today } = await setup();
    const yesterday = addDays(today, -1);
    const days = [...target.querySelectorAll<HTMLButtonElement>('[role="radiogroup"] [role="radio"]')];
    const pick = days.find((b) => b.dataset.date === yesterday) ?? null;
    if (!pick) {
      // Today is the first day of the week shown: step back a week.
      [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.getAttribute('aria-label') === 'Previous week')!.click();
      flushSync();
    }
    target.querySelector<HTMLButtonElement>(`[role="radio"][data-date="${yesterday}"]`)!.click();
    flushSync();
    row('Water').querySelector<HTMLElement>('.ring')!.click();
    flushSync();
    expect(session.replica.checkins.get(`water_${yesterday.replaceAll('-', '')}`)!.count).toBe(1);
    expect(session.replica.checkins.get(`water_${today.replaceAll('-', '')}`)).toBeUndefined();
    expect(row('Water').textContent).not.toContain('of 8 today');
    unmount(comp);
  });

  it('adds a habit on set days', async () => {
    const { target, session, comp, field, today } = await setup();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'New habit')!.click();
    flushSync();
    const input = field('Habit name')!;
    input.value = 'Run';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    pick(document.querySelector<HTMLElement>('[aria-label^="How often"]')!, 'On set days');
    flushSync();
    // Mon to Fri start picked; drop Tuesday and Thursday.
    const dayButton = (d: string) =>
      [...document.querySelectorAll<HTMLButtonElement>('.days button')].find((b) => b.textContent?.trim() === d)!;
    dayButton('Tue').click();
    dayButton('Thu').click();
    const hue = nextHue(session.replica.habits.values());
    pick(document.querySelector<HTMLElement>('[role="dialog"] [aria-label^="Icon"]')!, 'Dumbbell');
    flushSync();
    document.querySelector('[role="dialog"] form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const run = [...session.replica.habits.values()].find((h) => h.name === 'Run')!;
    expect(run).toMatchObject({ space_id: 'p', schedule: { days: [1, 3, 5] }, target: 1, starts: today, color: hue, icon: 'dumbbell' });
    expect(run.position > 'b').toBe(true);
    expect(names(target)).toEqual(['Read', 'Water', 'Run']);
    unmount(comp);
  });

  it('opens New habit when asked from elsewhere', async () => {
    const { ui, comp, field } = await setup();
    expect(field('Habit name')).toBeNull();
    ui.create('habit');
    flushSync();
    expect(ui.creating).toBeNull();
    expect(field('Habit name')).not.toBeNull();
    unmount(comp);
  });

  it('says so when there are no habits', async () => {
    const { target, session, comp } = await setup();
    for (const id of ['read', 'water']) session.replica.edit('habit', id, { deleted: true });
    flushSync();
    expect(target.querySelector('h1')!.textContent).toBe('Habits');
    expect(target.textContent).toContain('No habits yet');
    expect([...target.querySelectorAll('button')].filter((b) => b.textContent?.trim() === 'New habit')).toHaveLength(2);
    unmount(comp);
  });
});

describe('habit panel', () => {
  async function open() {
    const s = await setup();
    s.target.querySelector<HTMLButtonElement>('.habit .mica-row-open-text')!.click();
    flushSync();
    expect(s.session.replica.habits.get('read')).toBeDefined();
    const panelTarget = document.createElement('div');
    document.body.append(panelTarget);
    const { default: HabitPanel } = await import('./HabitPanel.svelte');
    const screen = new Screen(s.session, s.ui);
    const panel = mount(HabitPanel, {
      target: panelTarget,
      props: {
        screen,
        // The app passes the habit's latest row; edits replace it.
        get habit() {
          return s.session.replica.habits.get('read')!;
        },
      },
    });
    flushSync();
    // mica's Sheet draws itself at the end of the page, not in the target.
    return { ...s, panelTarget: document.querySelector<HTMLElement>('.habit-panel')!, panel };
  }

  it('opens from the page with the streak and a month of days', async () => {
    const { ui, panelTarget, panel, comp, today } = await open();
    expect(ui.habit).toBe('read');
    const stats = [...panelTarget.querySelectorAll('.stats [role="group"]')].map((n) => n.textContent?.replace(/\s+/g, ' ').trim());
    expect(stats).toEqual(['Streak 3 days', 'Best 3 days']);
    const thisMonth = [1, 2, 3].map((n) => addDays(today, -n)).filter((d) => d.slice(0, 7) === today.slice(0, 7));
    expect(panelTarget.querySelectorAll('.mica-month-grid .mica-month-grid-cell.done')).toHaveLength(thisMonth.length);
    // Done the last three days: those weekdays are full, the rest not counted yet.
    const bars = [...panelTarget.querySelectorAll('.mica-weekday-bars tbody td')].map((b) => b.textContent?.trim());
    expect(bars.filter((b) => b === '100%')).toHaveLength(3);
    expect(bars.filter((b) => b === 'nothing due')).toHaveLength(4);

    // A click on a day ticks it; Alt-click skips it.
    const day = panelTarget.querySelector<HTMLButtonElement>(`.mica-month-grid [data-date="${today}"]`)!;
    day.click();
    flushSync();
    expect(panelTarget.querySelector(`.mica-month-grid [data-date="${today}"]`)!.classList.contains('done')).toBe(true);
    day.dispatchEvent(new PointerEvent('pointerdown', { altKey: true, bubbles: true }));
    day.dispatchEvent(new MouseEvent('click', { altKey: true, bubbles: true }));
    flushSync();
    const after = panelTarget.querySelector(`.mica-month-grid [data-date="${today}"]`)!;
    expect(after.classList.contains('skipped')).toBe(true);
    expect(after.getAttribute('aria-label')).toMatch(/: skipped$/);
    // With no Alt key (a touch screen), Skip days makes a tap skip: here it clears the skip.
    [...panelTarget.querySelectorAll<HTMLButtonElement>('.skip button')].find((b) => b.textContent?.trim() === 'Skip days')!.click();
    flushSync();
    expect(panelTarget.querySelector('.skip .hint')?.textContent).toContain('Tap a day to skip it');
    panelTarget.querySelector<HTMLButtonElement>(`.mica-month-grid [data-date="${today}"]`)!.click();
    flushSync();
    expect(panelTarget.querySelector(`.mica-month-grid [data-date="${today}"]`)!.classList.contains('skipped')).toBe(false);
    unmount(panel);
    unmount(comp);
  });

  it('sets how long each time takes, and says what that is a week', async () => {
    const { session, panelTarget, panel, comp } = await open();
    const habit = () => session.replica.habits.get('read')!;
    expect(habit().minutes).toBeNull();
    expect(panelTarget.textContent).toContain("Until it's set, the habit isn't counted in the week.");
    [...panelTarget.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === '30m')!.click();
    flushSync();
    expect(habit().minutes).toBe(30);
    // Every day, once a day: seven half hours.
    expect(panelTarget.textContent).toContain('3h 30m a week, as scheduled.');

    const input = [...panelTarget.querySelectorAll<HTMLInputElement>('input')].find((i) => i.value === '30m')!;
    input.value = '25h';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    flushSync();
    expect(habit().minutes).toBe(30);
    expect(panelTarget.textContent).toContain('One time can take up to a day.');
    unmount(panel);
    unmount(comp);
  });

  it('edits the schedule and target, archives and deletes', async () => {
    const { session, ui, panelTarget, panel, comp } = await open();
    pick(panelTarget.querySelector<HTMLElement>('#h-often')!, '3× a week');
    expect(session.replica.habits.get('read')!.schedule).toEqual({ per_week: 3 });
    const target = panelTarget.querySelector<HTMLInputElement>('#h-target')!;
    target.value = '2';
    target.dispatchEvent(new Event('change', { bubbles: true }));
    expect(session.replica.habits.get('read')!.target).toBe(2);
    pick(panelTarget.querySelector<HTMLElement>('#h-often')!, 'On set days');
    expect(session.replica.habits.get('read')!.schedule).toEqual({ days: [1, 2, 3, 4, 5] });
    // The day toggles sit in a group named "Days".
    const days = () =>
      [...panelTarget.querySelectorAll('[role="group"][aria-labelledby]')].find(
        (g) => document.getElementById(g.getAttribute('aria-labelledby')!)?.textContent?.trim() === 'Days',
      )!;
    const day = (d: string) => [...days().querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === d)!;
    day('Mon').click();
    flushSync();
    expect(session.replica.habits.get('read')!.schedule).toEqual({ days: [2, 3, 4, 5] });
    expect(day('Mon').getAttribute('aria-pressed')).toBe('false');
    const button = (t: string) => [...panelTarget.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === t)!;
    pick(panelTarget.querySelector<HTMLElement>('#h-color')!, 'Pink');
    expect(session.replica.habits.get('read')!.color).toBe('pink');
    pick(panelTarget.querySelector<HTMLElement>('#h-icon')!, 'Book');
    expect(session.replica.habits.get('read')!.icon).toBe('book');
    pick(panelTarget.querySelector<HTMLElement>('#h-icon')!, 'First letter');
    expect(session.replica.habits.get('read')!.icon).toBe('');
    button('Archive').click();
    expect(session.replica.habits.get('read')!.archived).toBe(true);
    button('Delete').click();
    flushSync();
    // It asks first, since the check-ins go with it.
    expect(session.replica.habits.get('read')!.deleted).toBe(false);
    const ask = [...document.querySelectorAll('.mica-dialog')].find((d) => d.textContent?.includes('Delete Read?'))!;
    expect(ask.textContent).toContain('Its check-ins go with it.');
    [...ask.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Delete habit')!.click();
    flushSync();
    expect(session.replica.habits.get('read')!.deleted).toBe(true);
    expect(ui.habit).toBeNull();
    expect(lastToast()?.text).toBe('Deleted Read');
    lastToast()!.undo!();
    expect(session.replica.habits.get('read')!.deleted).toBe(false);
    unmount(panel);
    unmount(comp);
  });
});

describe('today rings', () => {
  it('shows the day’s habits, ticks on tap and skips on a hold', async () => {
    const { session, ui, comp, today } = await setup();
    unmount(comp);
    const { default: TodayPage } = await import('./TodayPage.svelte');
    const target = document.createElement('div');
    document.body.append(target);
    const page = mount(TodayPage, { target, props: { screen: new Screen(session, ui) } });
    flushSync();
    const ring = (name: string) =>
      [...target.querySelectorAll('.hab')].find((b) => b.textContent?.includes(name))!.querySelector<HTMLButtonElement>('.ring')!;
    expect([...target.querySelectorAll('.hab .name')].map((s) => s.textContent)).toEqual(['Read', 'Water']);
    expect(target.querySelector('.habits .n')!.textContent).toBe('0 of 2');

    ring('Read').click();
    flushSync();
    expect(target.querySelector('.habits .n')!.textContent).toBe('1 of 2');

    vi.useFakeTimers();
    ring('Water').dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    vi.advanceTimersByTime(600);
    ring('Water').dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
    ring('Water').click(); // The click that ends the hold does nothing more.
    vi.useRealTimers();
    flushSync();
    expect(session.replica.checkins.get(`water_${today.replaceAll('-', '')}`)).toMatchObject({ count: 0, skipped: true });

    // Shift+Enter is the hold from the keyboard: it takes the skip back.
    ring('Water').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', shiftKey: true, bubbles: true }));
    flushSync();
    expect(session.replica.checkins.get(`water_${today.replaceAll('-', '')}`)).toMatchObject({ skipped: false });

    target.querySelector<HTMLButtonElement>('.habits .to')!.click();
    expect([ui.page, ui.tab]).toEqual(['habits', 'habits']);
    unmount(page);
  });
});

describe('palette', () => {
  it('goes to Habits and ticks one that is not done', async () => {
    const { session, ui, comp, today } = await setup();
    unmount(comp);
    const { commands } = await import('../lib/palette');
    const screen = new Screen(session, ui);
    const list = commands(screen, () => {});
    expect(list.filter((c) => c.id.startsWith('tick-')).map((c) => c.label)).toEqual([
      'Tick Read for today',
      'Tick Water for today',
    ]);
    list.find((c) => c.id === 'tick-read')!.run();
    expect(session.replica.checkins.get(`read_${today.replaceAll('-', '')}`)!.count).toBe(1);
    ui.showView('inbox');
    list.find((c) => c.id === 'habits')!.run();
    expect(ui.page).toBe('habits');
  });
});

describe('habits page on a wide screen', () => {
  it('lines habits up in columns with their last weeks drawn out', async () => {
    const view = window as unknown as { happyDOM: { setViewport(v: { width: number; height: number }): void } };
    view.happyDOM.setViewport({ width: 1600, height: 900 });
    try {
      const { target, session, ui, comp, today } = await setup();
      const head = target.querySelector<HTMLElement>('.mica-list-columns .mica-list-columns-head')!;
      const labels = [...head.children].map((c) => c.textContent?.trim());
      expect([...labels.slice(0, 2), ...labels.slice(3)]).toEqual(['', 'Habit', 'Streak', '30 days', 'Today']);
      // Month names sit over the history column.
      expect(head.children[2]!.querySelector('.mica-history-strip')?.textContent).toMatch(/\p{L}{3}/u);

      const read = [...target.querySelectorAll<HTMLElement>('.mica-column-row')].find((r) => r.textContent?.includes('Read'))!;
      expect(read.querySelector('.mica-column-row-cell.main .mica-row-open-text')?.textContent?.trim()).toBe('Read');
      expect(read.querySelector('[data-column="streak"]')?.textContent?.trim()).toBe('3 days');
      expect(read.querySelector('[data-column="rate"]')?.textContent?.trim()).toBe('100%');
      const strip = read.querySelector('[role="group"][aria-label="Read, the last weeks"]')!;
      expect(strip.querySelector('.mica-history-strip-cell.today')?.classList).toContain('empty');

      read.querySelector<HTMLButtonElement>('.ring')!.click();
      flushSync();
      expect(session.replica.checkins.get(`read_${today.replaceAll('-', '')}`)!.count).toBe(1);
      expect(strip.querySelector('.mica-history-strip-cell.today')?.classList).toContain('done');
      expect(read.querySelector('[data-column="streak"]')?.textContent?.trim()).toBe('4 days');

      read.querySelector<HTMLButtonElement>('.open')!.click();
      flushSync();
      expect(ui.habit).toBe('read');
      unmount(comp);
    } finally {
      view.happyDOM.setViewport({ width: 1024, height: 768 });
    }
  });
});
