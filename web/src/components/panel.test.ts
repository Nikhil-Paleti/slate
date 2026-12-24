// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { toISODate } from 'mica';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { labelColor } from '../lib/quickadd';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { choose, pick } from '../lib/test/pick';
import { Ui } from '../lib/ui.svelte';
import TaskPanel from './TaskPanel.svelte';
import { lastToast } from '../lib/test/toast';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'label', id: string, fields: Record<string, unknown>, agent?: string) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil', agent);
    }
  };
  put('label', 'perf', { name: 'perf', color: '#4b4acf' });
  put('task', 'i1', {
    
    title: 'Profile the sweep',
    description: '# Goal\nKeep it to **one page**. <script>x</script>',
    priority: 3,
    status: 'todo',
    old_id: 'WRK-41',
  });
  const session = new Session({
    storage: localStorage,
    store: new MemoryStore(),
    api: new Api('', server.fetch),
    openStream: null,
    navigate: () => {},
  });
  await session.open();
  put('task', 'i1', { priority: 1 }, 'claude');
  await session.sync.cycle();
  const screen = new Screen(session, new Ui(localStorage));
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(TaskPanel, {
    target,
    props: {
      screen,
      get task() {
        return session.replica.tasks.get('i1')!;
      },
    },
  });
  flushSync();
  // mica's Sheet draws itself at the end of the page, not in the target.
  return { session, screen, target: sheet(), comp };
}

/** The open task panel: the newest one, when another is still on the page. */
function sheet(): HTMLElement {
  return [...document.querySelectorAll<HTMLElement>('.task-panel')].at(-1)!;
}

/** The text field with this label. */
function field(target: HTMLElement, name: string): HTMLInputElement {
  const label = [...target.querySelectorAll('label')].find((l) => l.textContent?.trim() === name)!;
  return target.querySelector<HTMLInputElement>(`#${CSS.escape(label.htmlFor)}`)!;
}

/** The editor's title box, a textarea named Title. */
const titleBox = (target: HTMLElement) =>
  [...target.querySelectorAll<HTMLTextAreaElement>('textarea')].find((a) => a.labels?.[0]?.textContent === 'Title')!;

/** The rows of its details, by name. */
const rows = (target: HTMLElement) => [...target.querySelectorAll<HTMLElement>('[data-row]')].map((r) => r.dataset.row);
/** The small words under the day. */
const words = (target: HTMLElement) => [...target.querySelectorAll('.rows .mica-list-row-description button')].map((b) => b.textContent!.trim());
const word = (target: HTMLElement, name: string) =>
  [...target.querySelectorAll<HTMLButtonElement>('.rows .mica-list-row-description button')].find((b) => b.textContent!.trim() === name)!;

/** Presses the line its history folds into. */
function unfoldHistory(target: HTMLElement): HTMLButtonElement {
  const line = target.querySelector<HTMLButtonElement>('.history button')!;
  line.click();
  flushSync();
  return line;
}

/** Opens the More menu in the header and presses one of its items. */
function menu(target: HTMLElement, name: string) {
  target.querySelector<HTMLButtonElement>('button[aria-label="More"]')!.click();
  flushSync();
  const item = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => m.textContent?.trim().startsWith(name))!;
  item.click();
  flushSync();
}

describe('task panel', () => {
  it('shows the task with its description rendered safely', async () => {
    const { target, comp } = await setup();
    expect(target.querySelector('h1')?.textContent).toBe('Goal');
    expect(target.querySelector('.mica-prose strong')?.textContent).toBe('one page');
    expect(target.querySelector('.mica-prose script')).toBeNull();
    // The description comes before the properties, and Status leads them.
    const body = target.querySelector('.body')!;
    expect([...body.children].indexOf(body.querySelector('.description')!)).toBeLessThan([...body.children].indexOf(body.querySelector('.rows')!));
    expect(rows(target)).toEqual(['status', 'day', 'estimate', 'topic', 'spaces', 'priority', 'due', 'labels']);
    // Its id is only in the menu.
    expect(target.textContent).not.toContain('WRK-41');
    unfoldHistory(target);
    expect(target.textContent).toMatch(/Priority raised\s*claude ·/);
    unmount(comp);
  });

  it('dates its history with mica\'s relative times', async () => {
    const { session, target, comp } = await setup();
    const task = session.replica.tasks.get('i1')!;
    const times = [...target.querySelectorAll('time.mica-relative-time')].map((t) => t.getAttribute('datetime'));
    expect(times).toContain(new Date(task.updated).toISOString());
    unmount(comp);
  });

  /** The plan box, and its two fields. */
  const box = () => document.querySelector<HTMLElement>('.mica-dialog');
  const setEstimate = (root: ParentNode, text: string) => {
    const field = root.querySelector<HTMLInputElement>('input[aria-label="Estimate"]')!;
    field.focus();
    field.value = text;
    field.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    choose(document.querySelector<HTMLElement>('[role="option"]')!);
  };
  const setDay = (root: ParentNode, shortcut: string) => {
    root.querySelector<HTMLButtonElement>('button[aria-label^="Day"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLButtonElement>('.mica-date-field-shortcuts button')].find((b) => b.textContent?.trim() === shortcut)!.click();
    flushSync();
  };
  const press = (name: string) => {
    [...box()!.querySelectorAll('button')].find((b) => b.textContent?.trim() === name)!.click();
    flushSync();
  };

  it('is one card: no status makes it a note, and a status makes it a task with its plan', async () => {
    const { target, session, comp } = await setup();
    const task = () => session.replica.tasks.get('i1')!;
    const day = toISODate(new Date());
    session.replica.edit('task', 'i1', { estimate: 45, do_on: day });
    flushSync();
    expect(target.querySelector('#p-priority')).not.toBeNull();
    pick(target.querySelector<HTMLElement>('#p-status')!, 'Note No status');
    expect(task().status).toBeNull();
    expect(lastToast()?.text).toBe('“Profile the sweep” is a note now');
    for (const id of ['p-priority', 'p-due', 'p-day', 'p-estimate']) expect(target.querySelector(`#${id}`)).toBeNull();
    expect(target.textContent).toContain('Give it a status to make it a task.');
    expect(target.textContent).not.toContain('Add time');

    // It kept its plan, so there's nothing to ask.
    pick(target.querySelector<HTMLElement>('#p-status')!, 'Backlog');
    expect(box()).toBeNull();
    expect(task()).toMatchObject({ status: 'backlog', estimate: 45, do_on: day });
    expect(lastToast()?.text).toBe('“Profile the sweep” is a task now');
    lastToast()!.undo!();
    expect(task().status).toBeNull();
    unmount(comp);
  });

  it('asks a note for an estimate and a day before it becomes a task', async () => {
    const { target, session, comp } = await setup();
    const task = () => session.replica.tasks.get('i1')!;
    session.replica.edit('task', 'i1', { status: null });
    flushSync();
    const status = () => target.querySelector<HTMLElement>('#p-status')!;
    pick(status(), 'Todo');
    expect(box()?.querySelector('h2')?.textContent).toBe('Make it a task');
    press('Cancel');
    await vi.waitFor(() => expect(box()).toBeNull());
    // Cancel leaves it a note, and the field says so.
    expect(task()).toMatchObject({ status: null, estimate: null, do_on: null });
    expect(status().textContent).toContain('Note');

    pick(status(), 'Todo');
    const save = () => [...box()!.querySelectorAll('button')].find((b) => b.type === 'submit')!;
    expect(save().disabled).toBe(true);
    setEstimate(box()!, '1h 10m');
    setDay(box()!, 'Today');
    expect(save().disabled).toBe(false);
    press('Make it a task');
    expect(task()).toMatchObject({ status: 'todo', estimate: 70, do_on: toISODate(new Date()) });
    lastToast()!.undo!();
    expect(task()).toMatchObject({ status: null, estimate: null, do_on: null });
    unmount(comp);
  });

  it('asks an older task for its plan when it moves to In progress, and lets the rest go', async () => {
    const { target, session, comp } = await setup();
    const task = () => session.replica.tasks.get('i1')!;
    const status = () => target.querySelector<HTMLElement>('#p-status')!;
    pick(status(), 'Backlog');
    expect(task().status).toBe('backlog');
    pick(status(), 'In progress');
    expect(box()?.querySelector('h2')?.textContent).toBe('Plan it');
    press('Cancel');
    await vi.waitFor(() => expect(box()).toBeNull());
    expect(task().status).toBe('backlog');
    pick(status(), 'Done');
    expect(task().status).toBe('done');
    unmount(comp);
  });

  it('edits the description and title in place', async () => {
    const { target, session, comp } = await setup();
    const page = target.querySelector<HTMLElement>('.description [contenteditable="true"]')!;
    const e = new Event('paste', { bubbles: true, cancelable: true });
    Object.assign(e, { clipboardData: { files: [], types: ['text/plain'], getData: (t: string) => (t === 'text/plain' ? 'Done by Friday. ' : '') } });
    page.dispatchEvent(e);
    page.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(session.replica.tasks.get('i1')!.description).toBe('# Done by Friday. Goal\nKeep it to **one page**. <script>x</script>');

    // The title wraps in a box that grows with it, so a long one shows whole.
    const title = titleBox(target);
    expect(title.closest('.mica-text-field-box.grow')).not.toBeNull();
    title.value = 'Profile the full sweep';
    title.dispatchEvent(new Event('change', { bubbles: true }));
    expect(session.replica.tasks.get('i1')!.title).toBe('Profile the full sweep');
    // A pasted line break becomes a space: a title is one line.
    title.value = 'Profile the\nfull sweep';
    title.dispatchEvent(new Event('change', { bubbles: true }));
    expect(session.replica.tasks.get('i1')!.title).toBe('Profile the full sweep');
    unmount(comp);
  });

  it('ticks a task in the description, changing only that one', async () => {
    const { target, session, comp } = await setup();
    session.replica.edit('task', 'i1', { description: 'Before\n- [ ] one\n  - [ ] two\n- [x] three' });
    flushSync();
    const box = (name: string) => target.querySelector<HTMLInputElement>(`.description [aria-label="${name}"]`)!;
    const saved = () => {
      target.querySelector('.description [contenteditable="true"]')!.dispatchEvent(new FocusEvent('blur'));
      flushSync();
      return session.replica.tasks.get('i1')!.description;
    };
    box('two').click();
    expect(saved()).toBe('Before\n- [ ] one\n  - [x] two\n- [x] three');
    box('three').click();
    expect(saved()).toBe('Before\n- [ ] one\n  - [x] two\n- [ ] three');
    unmount(comp);
  });

  it('adds a label from the picker and removes it from its badge', async () => {
    const { target, session, comp } = await setup();
    const add = target.querySelector<HTMLInputElement>('input[aria-label="Add label"]')!;
    add.click();
    flushSync();
    choose([...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.trim() === 'perf')!);
    expect(session.replica.tasks.get('i1')!.labels).toEqual(['perf']);

    target.querySelector<HTMLButtonElement>('[aria-label="Remove perf"]')!.click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.labels).toEqual([]);
    unmount(comp);
  });

  it('makes a label by typing its name', async () => {
    const { target, session, screen, comp } = await setup();
    const type = (text: string) => {
      const add = target.querySelector<HTMLInputElement>('input[aria-label="Add label"]')!;
      add.click();
      add.value = text;
      add.dispatchEvent(new Event('input', { bubbles: true }));
      flushSync();
      choose([...document.querySelectorAll<HTMLElement>('[role="option"]')].at(-1)!);
    };
    const names = () => screen.labelsOf(session.replica.tasks.get('i1')!).map((l) => l.name);
    type('errand');
    expect(names()).toEqual(['errand']);
    expect(screen.labels.find((l) => l.name === 'errand')!.color).toBe(labelColor('errand'));
    // One it has already isn't made twice.
    type('Errand');
    expect(names()).toEqual(['errand']);
    expect(screen.labels).toHaveLength(2);
    unmount(comp);
  });

  it('sets and clears the due date', async () => {
    const { target, session, comp } = await setup();
    const shortcut = (name: string) =>
      [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find((b) => b.textContent?.trim() === name)!;
    target.querySelector<HTMLButtonElement>('#p-due')!.click();
    flushSync();
    shortcut('Today').click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.due).toBe(toISODate(new Date()));

    target.querySelector<HTMLButtonElement>('#p-due')!.click();
    flushSync();
    shortcut('Clear').click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.due).toBeNull();
    unmount(comp);
  });

  it('sets its day apart from the due date, and keeps one once it has it', async () => {
    const { target, session, comp } = await setup();
    const task = () => session.replica.tasks.get('i1')!;
    setDay(target, 'Tomorrow');
    const tomorrow = new Date();
    tomorrow.setDate(tomorrow.getDate() + 1);
    expect(task()).toMatchObject({ do_on: toISODate(tomorrow), due: null });
    setDay(target, 'Clear');
    expect(task().do_on).toBe(toISODate(tomorrow));
    expect(lastToast()?.text).toContain('A task needs a day.');
    session.replica.edit('task', 'i1', { status: 'done' });
    flushSync();
    setDay(target, 'Clear');
    expect(task().do_on).toBeNull();
    unmount(comp);
  });

  it('takes a last day once it has a day, and keeps its length when the day moves', async () => {
    const { target, session, comp } = await setup();
    const task = () => session.replica.tasks.get('i1')!;
    const ahead = (n: number) => {
      const d = new Date();
      d.setDate(d.getDate() + n);
      return toISODate(d);
    };
    const last = () => target.querySelector<HTMLButtonElement>('#p-until');
    const pick = (field: string, what: string) => {
      target.querySelector<HTMLButtonElement>(field)!.click();
      flushSync();
      pickIn(what);
    };
    const addWith = async (name: string) => {
      word(target, name).click();
      await vi.waitFor(() => expect(last()!.getAttribute('aria-expanded')).toBe('true'));
    };
    const pickIn = (what: string) => {
      // The calendar closed before may still be on its way out.
      const open = document.querySelector('[data-state="open"] .mica-date-field-shortcuts')!;
      [...open.querySelectorAll('button')].find((b) => b.textContent?.trim() === what)!.click();
      flushSync();
    };
    // The words that offer it come with the day.
    expect(words(target)).toEqual([]);
    pick('#p-day', 'Today');
    expect(last()).toBeNull();
    expect(words(target)).toEqual(['Add time', 'Add last day', 'Repeat']);
    await addWith('Add last day');
    pickIn('Tomorrow');
    expect(words(target)).toEqual(['Add time', 'Repeat']);
    expect(task()).toMatchObject({ do_on: ahead(0), do_until: ahead(1) });
    pick('#p-day', 'Tomorrow');
    expect(task()).toMatchObject({ do_on: ahead(1), do_until: ahead(2) });
    pick('#p-until', 'Clear');
    expect(task()).toMatchObject({ do_on: ahead(1), do_until: null });
    expect(last()).toBeNull();
    // Before its first day there's no last one to pick.
    await addWith('Add last day');
    pickIn('Today');
    expect(task().do_until).toBeNull();
    // Left empty, it goes, and the keys are back on the words.
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    flushSync();
    await vi.waitFor(() => expect(last()).toBeNull());
    await vi.waitFor(() => expect(document.activeElement?.textContent?.trim()).toBe('Add time'));
    unmount(comp);
  });

  it('shows the planned time beside the day, and offers one without', async () => {
    const { target, session, comp } = await setup();
    const at = () => target.querySelector<HTMLElement>('[data-row="day"] [aria-label="At"]');
    session.replica.edit('task', 'i1', { do_on: '2026-12-21' });
    flushSync();
    expect(at()).toBeNull();
    word(target, 'Add time').click();
    await vi.waitFor(() => expect(at()!.contains(document.activeElement)).toBe(true));
    // Left empty, it goes again.
    (document.activeElement as HTMLElement).blur();
    flushSync();
    expect(at()).toBeNull();
    session.replica.edit('task', 'i1', { do_at: '15:30' });
    flushSync();
    expect(at()!.textContent).toMatch(/3.*30.*PM|15.*30/);
    expect(words(target)).toEqual(['Add last day', 'Repeat']);
    unmount(comp);
  });

  it('repeats, and skips a turn from its menu', async () => {
    const { target, session, screen, comp } = await setup();
    screen.now = new Date('2026-12-25T10:00:00');
    const task = () => session.replica.tasks.get('i1')!;
    const row = () => target.querySelector<HTMLElement>('[data-row="repeats"]');
    const said = () => row()!.textContent!.replace(/\s+/g, ' ').trim();
    const items = () => [...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')];
    const labels = () => items().map((i) => i.textContent!.trim());
    const choose = (name: string) => {
      items().find((i) => i.textContent!.trim() === name)!.click();
      flushSync();
    };
    const unfold = async () => {
      if (row()) row()!.querySelector('button')!.click();
      else word(target, 'Repeat').click();
      await vi.waitFor(() => expect(items().length).toBeGreaterThan(0));
    };
    session.replica.edit('task', 'i1', { do_on: '2026-12-25' });
    flushSync();
    expect(row()).toBeNull();
    // Closed with nothing picked, it goes, and the keys are back on the words.
    await unfold();
    expect(labels()).toEqual(['Never', 'Every Friday', 'Every month on the 25th', 'Every year on Dec 25']);
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(row()).toBeNull());
    await vi.waitFor(() => expect(document.activeElement?.textContent?.trim()).toBe('Add time'));

    await unfold();
    choose('Every month on the 25th');
    expect(task()).toMatchObject({ repeats: { every: 'month', day: 25 }, repeat_day: '2026-12-25' });
    expect(said()).toBe('Every month on the 25th Next: Mon, Jan 25');
    expect(words(target)).toEqual(['Add time', 'Add last day']);

    // By the week, its days are in the same list.
    await vi.waitFor(() => expect(items()).toHaveLength(0));
    await unfold();
    choose('Every Friday');
    choose('Mon');
    expect(said()).toBe('Every Mon and Fri Next: Mon, Dec 28');
    choose('Fri');
    expect(items().find((i) => i.textContent!.trim() === 'Mon')!.getAttribute('aria-disabled')).toBe('true');
    choose('Never');
    expect(task().repeats).toBeNull();
    expect(row()).toBeNull();
    await vi.waitFor(() => expect(items()).toHaveLength(0));

    session.replica.edit('task', 'i1', { do_on: '2026-12-25', repeats: { every: 'week', days: [5] }, repeat_day: '2026-12-25' });
    flushSync();
    menu(target, 'Skip to Fri, Jan 1');
    expect(task()).toMatchObject({ do_on: '2027-01-01', repeat_day: '2027-01-01' });
    expect(lastToast()!.text).toBe('Skipped. “Profile the sweep” is back on Fri, Jan 1');
    lastToast()!.undo!();
    expect(task().do_on).toBe('2026-12-25');
    unmount(comp);
  });

  it('takes an estimate, typed or picked', async () => {
    const { target, session, comp } = await setup();
    const task = () => session.replica.tasks.get('i1')!;
    const field = () => target.querySelector<HTMLInputElement>('input[aria-label="Estimate"]')!;
    expect(field().placeholder).toBe('Add an estimate');
    session.replica.edit('task', 'i1', { estimate: 50 });
    flushSync();
    // Open work keeps an estimate, so there's nothing to take it away with.
    field().click();
    flushSync();
    expect([...document.querySelectorAll('[role="option"]')].map((o) => o.textContent?.trim())).toEqual(['15m', '30m', '45m', '50m', '1h', '2h', '4h']);
    setEstimate(target, '1h');
    expect(task().estimate).toBe(60);
    setEstimate(target, '1h 10m');
    expect(task().estimate).toBe(70);
    expect(field().value).toBe('1h 10m');
    unmount(comp);
  });

  it("undoes an agent's change, and history keeps it", async () => {
    const { target, session, comp } = await setup();
    const line = unfoldHistory(target);
    expect(line.textContent).toMatch(/^\s*claude changed this .* · Created Jan 1/);
    const undo = [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Undo')!;
    undo.click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.priority).toBe(3);
    expect(target.textContent).toContain('Priority raised');
    expect(target.textContent).toMatch(/claude ·.*· undone/);
    const buttons = [...target.querySelectorAll('button')].map((b) => b.textContent?.trim());
    expect(buttons).not.toContain('Undo');
    expect(buttons).not.toContain('Keep');
    unmount(comp);
  });

  it("shows the server's list of agents' changes, on a device that saw none of them", async () => {
    const server = fakeServer();
    const add = (field: string, value: unknown, at: number, agent?: string) =>
      server.add({ entity: 'task', id: 'i1', field, value, hlc: hlc(at) }, 'Nikhil', agent);
    add('title', 'Profile the sweep', 2);
    add('priority', 1, 5000, 'claude');
    add('status', 'done', 7000);
    const entry = { agent: 'claude', settled: null };
    server.agentChanges.set('i1', {
      since: 3000,
      changes: [
        { ...entry, id: 2, field: 'status', old: 'todo', value: 'in_progress', hlc: hlc(6000), at: 6000, settled: 'changed' },
        { ...entry, id: 1, field: 'priority', old: 3, value: 1, hlc: hlc(5000), at: 5000 },
      ],
    });
    const session = new Session({
      storage: localStorage,
      store: new MemoryStore(),
      api: new Api('', server.fetch),
      openStream: null,
      navigate: () => {},
    });
    await session.open();
    expect(session.replica.agentEdits.size).toBe(0);
    const screen = new Screen(session, new Ui(localStorage));
    const comp = mount(TaskPanel, {
      target: document.body,
      props: {
        screen,
        get task() {
          return session.replica.tasks.get('i1')!;
        },
      },
    });
    flushSync();
    const target = sheet();
    await vi.waitFor(() => {
      flushSync();
      if (target.querySelector('.history [aria-expanded="false"]')) unfoldHistory(target);
      expect(target.textContent).toContain('Priority raised');
    });
    expect(target.textContent).toContain('Status changed');
    const undos = () => [...target.querySelectorAll('button')].filter((b) => b.textContent?.trim() === 'Undo');
    // Only the change that still stands has Undo, and it goes back to the server's old value.
    expect(undos()).toHaveLength(1);
    undos()[0]!.click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.priority).toBe(3);
    expect(undos()).toHaveLength(0);
    expect(target.textContent).toMatch(/Priority raised\s*claude ·.*· undone/);

    // What came while this device was offline shows once it's back. The wait lets the undo's own ask pass.
    await new Promise((done) => setTimeout(done, 700));
    session.sync.connection = 'offline';
    flushSync();
    const list = server.agentChanges.get('i1')!;
    const due = { ...entry, id: 3, field: 'due', old: null, value: '2027-01-08', hlc: hlc(8000), at: 8000 };
    server.agentChanges.set('i1', { ...list, changes: [due, ...list.changes] });
    session.sync.connection = 'online';
    await vi.waitFor(() => {
      flushSync();
      expect(target.textContent).toContain('Due date changed');
    }, 3000);
    unmount(comp);
  });

  it('closes on Escape, but Escape in a field only leaves the field', async () => {
    const { target, screen, comp } = await setup();
    screen.ui.open = 'i1';
    const title = titleBox(target);
    title.focus();
    title.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    flushSync();
    expect(document.activeElement).not.toBe(title);
    expect(target.dataset.state).toBe('open');

    target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    flushSync();
    await vi.waitFor(() => expect(screen.ui.open).toBeNull());
    unmount(comp);
  });

  it('closes from its close button', async () => {
    const { target, screen, comp } = await setup();
    screen.ui.open = 'i1';
    target.querySelector<HTMLButtonElement>('button[aria-label="Close"]')!.click();
    flushSync();
    await vi.waitFor(() => expect(screen.ui.open).toBeNull());
    unmount(comp);
  });

  it('copies its link and its id from the menu, the one place that shows the id', async () => {
    const { target, session, comp } = await setup();
    session.replica.applyRemote({ entity: 'task', id: 'i1', field: 'short_id', value: '7k3m9x2q', hlc: hlc(9000), seq: 90, author: 'Nikhil' }, true);
    flushSync();
    const copied = vi.fn(async (_: string) => {});
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText: copied } });
    menu(target, 'Copy ID');
    await vi.waitFor(() => expect(lastToast()?.text).toBe('Copied 7k3m9x2q'));
    menu(target, 'Copy link');
    expect(copied.mock.calls.map(([t]) => t.replace(location.origin, ''))).toEqual(['7k3m9x2q', '/t/7k3m9x2q']);
    vi.unstubAllGlobals();
    unmount(comp);
  });

  it('says Archive in its header', async () => {
    const { target, session, comp } = await setup();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Archive')!.click();
    expect(session.replica.tasks.get('i1')!.archived_at).not.toBeNull();
    unmount(comp);
  });

  it('deletes with an undo note', async () => {
    const { target, session, comp } = await setup();
    menu(target, 'Delete');
    expect(session.replica.tasks.get('i1')!.deleted).toBe(true);
    expect(lastToast()?.text).toBe('Deleted “Profile the sweep”');
    lastToast()!.undo!();
    expect(session.replica.tasks.get('i1')!.deleted).toBe(false);
    unmount(comp);
  });
});
