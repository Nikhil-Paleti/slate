// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { toISODate } from 'mica';
import { describe, expect, it, vi } from 'vitest';
import { addSubtask } from '../lib/actions';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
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
  const put = (entity: 'space' | 'task' | 'label', id: string, fields: Record<string, unknown>, agent?: string) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil', agent);
    }
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('label', 'perf', { space_id: 'w', name: 'perf', color: '#4b4acf' });
  put('task', 'i1', {
    space_id: 'w',
    title: 'Profile the sweep',
    description: '# Goal\nKeep it to **one page**. <script>x</script>',
    priority: 3,
    number: 41,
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

describe('task panel', () => {
  it('shows the task with its description rendered safely', async () => {
    const { target, comp } = await setup();
    expect(target.querySelector('h1')?.textContent).toBe('Goal');
    expect(target.querySelector('.md strong')?.textContent).toBe('one page');
    expect(target.querySelector('.md script')).toBeNull();
    // The description comes before the properties, and Status leads them.
    const body = target.querySelector('.body')!;
    expect([...body.children].indexOf(body.querySelector('.description')!)).toBeLessThan([...body.children].indexOf(body.querySelector('.props')!));
    expect(body.querySelector('.props label')?.textContent?.trim()).toBe('Status');
    expect(target.textContent).toContain('WRK-41');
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

  it('switches a task to a note, which hides what a note has no use for', async () => {
    const { target, session, comp } = await setup();
    expect(target.querySelector('#p-priority')).not.toBeNull();
    const note = () => [...target.querySelectorAll<HTMLElement>('[role="radio"]')].find((b) => b.textContent?.trim() === 'Note')!;
    // A note needs a home first.
    note().click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.kind ?? 'task').toBe('task');
    expect(note().getAttribute('aria-checked')).toBe('false');
    session.replica.edit('interest', 'k', { name: 'Kernels', state: 'active' });
    session.replica.edit('task', 'i1', { interest_id: 'k' });
    flushSync();
    note().click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.kind).toBe('note');
    for (const id of ['p-priority', 'p-due', 'p-do-on']) expect(target.querySelector(`#${id}`)).toBeNull();
    expect(target.textContent).not.toContain('Estimate');
    expect(target.textContent).not.toContain('Add a subtask');
    unmount(comp);
  });

  it('edits status and adds a subtask', async () => {
    const { target, session, comp } = await setup();
    expect(target.querySelector('label[for="p-status"]')?.textContent?.trim()).toBe('Status');
    pick(target.querySelector<HTMLElement>('#p-status')!, 'In progress');
    expect(session.replica.tasks.get('i1')!.status).toBe('in_progress');

    const input = field(target, 'New subtask');
    input.value = 'Run the sweep';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.closest('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const kids = [...session.replica.tasks.values()].filter((i) => i.parent_id === 'i1');
    expect(kids.map((k) => k.title)).toEqual(['Run the sweep']);
    unmount(comp);
  });

  it('edits the description and title in place', async () => {
    const { target, session, comp } = await setup();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Edit description')!.click();
    flushSync();
    const area = [...target.querySelectorAll<HTMLTextAreaElement>('textarea')].find((a) => a !== titleBox(target))!;
    area.value = 'Done by Friday';
    area.dispatchEvent(new Event('input', { bubbles: true }));
    area.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(session.replica.tasks.get('i1')!.description).toBe('Done by Friday');
    expect(target.querySelector('.mica-prose')?.textContent).toBe('Done by Friday');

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
    const box = (line: number) => target.querySelector<HTMLInputElement>(`.md [data-line="${line}"]`)!;
    box(2).focus();
    box(2).click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.description).toBe('Before\n- [ ] one\n  - [x] two\n- [x] three');
    expect([1, 2, 3].map((n) => box(n).checked)).toEqual([false, true, true]);
    await vi.waitFor(() => expect(document.activeElement).toBe(box(2)));
    box(3).click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.description).toBe('Before\n- [ ] one\n  - [x] two\n- [ ] three');
    unmount(comp);
  });

  it('adds a label from the picker and removes it from its badge', async () => {
    const { target, session, comp } = await setup();
    const add = target.querySelector<HTMLInputElement>('input[aria-label="Add label"]')!;
    add.click();
    flushSync();
    choose([...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.trim() === 'perf')!);
    expect(session.replica.tasks.get('i1')!.labels).toEqual(['perf']);
    expect(target.querySelector('input[aria-label="Add label"]')).toBeNull();

    target.querySelector<HTMLButtonElement>('[aria-label="Remove perf"]')!.click();
    flushSync();
    expect(session.replica.tasks.get('i1')!.labels).toEqual([]);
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

  it('sets a Do on day apart from the due date', async () => {
    const { target, session, comp } = await setup();
    target.querySelector<HTMLButtonElement>('#p-do-on')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find((b) => b.textContent?.trim() === 'Tomorrow')!.click();
    flushSync();
    const tomorrow = new Date();
    tomorrow.setDate(tomorrow.getDate() + 1);
    expect(session.replica.tasks.get('i1')).toMatchObject({ do_on: toISODate(tomorrow), due: null });
    unmount(comp);
  });

  it('shows the planned time beside the Do on day', async () => {
    const { target, session, comp } = await setup();
    session.replica.edit('task', 'i1', { do_on: '2026-12-21', do_at: '15:30' });
    flushSync();
    const at = target.querySelector('.when [role="group"][aria-label="At"], .when [aria-label="At"]');
    expect(at).not.toBeNull();
    expect(at!.textContent).toMatch(/3.*30.*PM|15.*30/);
    unmount(comp);
  });

  it('takes an estimate, in days once the space has a day length, and warns without one', async () => {
    const { target, session, comp } = await setup();
    const task = () => session.replica.tasks.get('i1')!;
    const estimate = () => target.querySelector<HTMLElement>('.estimate')!;
    const field = () => estimate().querySelector<HTMLInputElement>('input')!;
    const type = (text: string) => {
      field().value = text;
      field().dispatchEvent(new Event('input', { bubbles: true }));
      field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
      flushSync();
    };
    // A new task is Todo: counted in the week only with an estimate, so it says so.
    expect(task().status).toBe('todo');
    expect(estimate().textContent).toContain("Todo without an estimate isn't counted in the week.");

    [...estimate().querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === '1h')!.click();
    flushSync();
    expect(task().estimate).toBe(60);
    expect(estimate().textContent).not.toContain('without an estimate');

    // No day length yet: days aren't read, and the estimate stays.
    type('2d');
    expect(task().estimate).toBe(60);
    session.replica.edit('space', 'w', { day_min: 450 });
    flushSync();
    type('2d');
    expect(task().estimate).toBe(900);

    type('');
    expect(task().estimate).toBeNull();
    unmount(comp);
  });

  it('shows subtask progress, ticks one done and links back to the parent', async () => {
    const { target, session, screen, comp } = await setup();
    const kid = addSubtask(session.replica, session.replica.tasks.get('i1')!, 'Run the sweep')!;
    const other = addSubtask(session.replica, session.replica.tasks.get('i1')!, 'Write it up')!;
    flushSync();
    expect(target.querySelector('[aria-label="Subtasks of WRK-41"]')).not.toBeNull();
    expect(target.textContent).toContain('0 of 2 done');

    target.querySelector<HTMLElement>('[role="checkbox"][aria-label="Run the sweep"]')!.click();
    flushSync();
    expect(session.replica.tasks.get(kid)!.status).toBe('done');
    expect(target.textContent).toContain('1 of 2 done');

    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Write it up')!.click();
    expect(screen.ui.open).toBe(other);
    unmount(comp);

    const child = document.createElement('div');
    document.body.append(child);
    const sub = mount(TaskPanel, { target: child, props: { screen, task: session.replica.tasks.get(kid)! } });
    flushSync();
    expect(sheet().textContent).not.toContain('Subtasks');
    sheet().querySelector<HTMLButtonElement>('[aria-label="Sub-task of WRK-41, Profile the sweep"]')!.click();
    expect(screen.ui.open).toBe('i1');
    unmount(sub);
  });

  it("undoes an agent's change, and history keeps it", async () => {
    const { target, session, comp } = await setup();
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
    server.add({ entity: 'space', id: 'w', field: 'key', value: 'WRK', hlc: hlc(1) });
    add('space_id', 'w', 1);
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

  it('deletes with an undo note', async () => {
    const { target, session, screen, comp } = await setup();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Delete task')!.click();
    expect(session.replica.tasks.get('i1')!.deleted).toBe(true);
    expect(lastToast()?.text).toBe('Deleted WRK-41');
    lastToast()!.undo!();
    expect(session.replica.tasks.get('i1')!.deleted).toBe(false);
    unmount(comp);
  });
});
