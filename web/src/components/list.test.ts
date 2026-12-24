// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Api } from '../lib/api';
import { addLink } from '../lib/links';
import { MemoryStore } from '../lib/persist';
import { planning } from '../lib/planning.svelte';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { setOpenIn } from '../lib/settings';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import TaskList from './TaskList.svelte';
import Sidebar from './Sidebar.svelte';

async function screen() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'task' | 'topic' | 'label' | 'checkitem', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('label', 'perf', { name: 'perf', color: '#4b4acf' });
  put('topic', 'dash', { name: 'Perf dashboard' });
  put('task', 'i1', { title: 'Fix flaky test', priority: 1, labels: ['perf'], topic_id: 'dash', old_id: 'WRK-45', status: 'todo' });
  put('task', 'i2', { title: 'Old thing', status: 'done', old_id: 'WRK-40' });
  put('checkitem', 'k1', { task_id: 'i1', text: 'Repro', done: true, position: 'i' });
  put('checkitem', 'k2', { task_id: 'i1', text: 'Fix', done: false, position: 'r' });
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

describe('list screen', () => {
  it('draws the sidebar and the rows', async () => {
    const s = await screen();
    const target = document.createElement('div');
    document.body.append(target);
    const side = mount(Sidebar, { target, props: { screen: s } });
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    const text = target.textContent ?? '';
    expect(text).toContain('Synced');
    expect(text).toContain('Perf dashboard');
    expect(text).toContain('Fix flaky test');
    // Ids stay out of the list.
    expect(text).not.toContain('WRK-');
    // Done starts folded.
    expect(text).not.toContain('Old thing');
    expect(target.querySelector('[data-task="i1"] [aria-label="Checklist 1 of 2 done"]')?.parentElement?.textContent?.trim()).toBe('1/2');
    const badge = target.querySelector<HTMLElement>('[data-task="i1"] .mica-badge')!;
    expect(badge.textContent?.trim()).toBe('perf');
    expect(badge.style.getPropertyValue('--hue')).toBe('#4b4acf');

    target.querySelector<HTMLButtonElement>('.rows [aria-expanded="false"]')!.click();
    flushSync();
    // Let the group's slide finish before the list goes away.
    await new Promise((r) => setTimeout(r, 200));
    expect(target.textContent).toContain('Old thing');

    target.querySelector<HTMLButtonElement>('[data-task="i1"] .open')!.click();
    flushSync();
    expect(s.ui.open).toBe('i1');
    expect(target.querySelector('[data-task="i1"] .open')!.getAttribute('aria-current')).toBe('true');

    unmount(side);
    unmount(list);
  });

  it('says what blocks a task, and how many of its related tasks are done', async () => {
    const s = await screen();
    const r = s.session.replica;
    for (const [id, status] of [['i3', 'todo'], ['i4', 'done'], ['i5', 'todo']] as const) r.edit('task', id, { title: id, status });
    addLink(r, 'i1', 'i3', 'relates');
    addLink(r, 'i1', 'i4', 'relates');
    addLink(r, 'i1', 'i5', 'blocked_by');
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    const row = target.querySelector<HTMLElement>('[data-task="i1"]')!;
    expect(row.querySelector('[aria-label="Related tasks: 1 of 2 done"]')).not.toBeNull();
    // One related task says next to nothing.
    expect(target.querySelector('[data-task="i3"] [aria-label^="Related"]')).toBeNull();
    const line = row.querySelector<HTMLElement>('.mica-parent-line')!;
    expect(line.textContent?.trim()).toBe('Blocked by i5');
    line.click();
    flushSync();
    expect(s.ui.open).toBe('i5');

    r.edit('task', 'i5', { status: 'done' });
    flushSync();
    expect(target.querySelector('[data-task="i1"] .mica-parent-line')).toBeNull();
    unmount(list);
    target.remove();
  });

  it('shows a header button\'s key in a tooltip, with the side bar open too', async () => {
    const s = await screen();
    setOpenIn(s.session.replica, 'side');
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    s.ui.open = 'i1';
    flushSync();
    expect(target.querySelectorAll('.mica-page-header .mica-kbd').length).toBe(0);
    const button = [...target.querySelectorAll('.mica-page-header button')].find((b) => b.textContent?.trim() === 'New card')!;
    button.dispatchEvent(new PointerEvent('pointerenter', { bubbles: true, pointerType: 'mouse' }));
    button.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse' }));
    await vi.waitFor(() => expect(document.querySelector('.mica-shortcut-tip .mica-kbd')?.textContent).toContain('C'), 2000);
    unmount(list);
  });

  it('archives from a row without opening it', async () => {
    const s = await screen();
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();
    const button = target.querySelector<HTMLButtonElement>(`[data-task="i1"] [aria-label="Archive Fix flaky test"]`)!;
    // At the end of the row, past the due date, not where a press opens the task.
    const due = target.querySelector('[data-task="i1"] .due')!;
    expect(due.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    button.click();
    flushSync();
    expect(s.session.replica.tasks.get('i1')!.archived_at).not.toBeNull();
    expect(s.ui.open).toBeNull();
    expect(target.querySelector('[data-task="i1"]')).toBeNull();
    unmount(list);
  });

  it('switches a topic’s view and grouping from the bar', async () => {
    const s = await screen();
    s.ui.showTopic('dash');
    s.ui.addTo = { status: 'todo' };
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    expect(target.querySelector('h1')?.textContent).toBe('Perf dashboard');
    expect(target.querySelector('nav[aria-label="Breadcrumb"]')?.textContent).toContain('Spaces');

    const board = [...target.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent?.includes('Board'))!;
    board.click();
    flushSync();
    expect(s.ui.layout).toBe('board');

    const group = [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.includes('Group: Status'))!;
    group.click();
    flushSync();
    const choice = (text: string) =>
      [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find((m) => m.textContent?.includes(text))!;
    expect(choice('Status').getAttribute('aria-checked')).toBe('true');
    expect(choice('Priority').getAttribute('aria-checked')).toBe('false');
    expect(choice('Under their parent').getAttribute('aria-checked')).toBe('true');
    // The board has no frames to group by.
    expect(choice('Frame')).toBeUndefined();
    choice('Priority').click();
    flushSync();
    expect(s.ui.groupBy).toBe('priority');

    const view = (name: string) => {
      [...target.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent?.includes(name))!.click();
      flushSync();
    };
    // Notes sit in each view, so they have none of their own.
    expect([...target.querySelectorAll('.view-bar [role="radio"]')].map((b) => b.textContent?.replace(/\s+/g, ' ').trim())).toHaveLength(3);
    view('Canvas');
    expect(s.ui.layout).toBe('canvas');
    view('List');
    expect(s.ui.layout).toBe('list');

    const add = [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.includes('New card'))!;
    add.click();
    expect(s.ui.adding).toBe('');
    expect(s.ui.addTo).toBeNull();
    unmount(list);
  });

  it('keeps the keyboard hints out of the way until ? asks for them', async () => {
    const s = await screen();
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();
    expect(target.querySelector('footer')).toBeNull();
    const press = () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: '?', shiftKey: true, bubbles: true }));
      flushSync();
    };
    press();
    expect(target.querySelector('footer')?.textContent).toContain('priority');
    press();
    expect(target.querySelector('footer')).toBeNull();
    unmount(list);
  });

  it('shows an empty topic as a place to add the first task', async () => {
    const s = await screen();
    s.session.replica.create('topic', { name: 'Empty one', status: 'active', position: 'z' });
    const empty = [...s.session.replica.topics.values()].find((p) => p.name === 'Empty one')!;
    s.ui.showTopic(empty.id);
    s.ui.layout = 'list';
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    expect(target.textContent).toContain('No cards yet');
    expect(target.querySelector('[role="progressbar"]')).toBeNull();
    expect(target.textContent).not.toContain('0%');
    const add = target.querySelector<HTMLButtonElement>('.mica-empty-state .primary')!;
    expect(add.textContent).toContain('New card');
    add.click();
    expect(s.ui.adding).toBe('');
    unmount(list);
  });

  it('lists notes with the tasks, under a heading of their own', async () => {
    const s = await screen();
    s.session.replica.create('task', { title: 'Link to the spec', status: null, topic_id: 'dash', position: 'a' });
    s.ui.showTopic('dash');
    s.ui.layout = 'list';
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    expect(target.textContent).toContain('Fix flaky test');
    // Notes sit with the tasks, under a heading of their own.
    const note = [...target.querySelectorAll('[data-task]')].find((r) => r.textContent?.includes('Link to the spec'))!;
    expect(note.closest('.mica-list-group')?.querySelector('.mica-list-group-title')?.textContent).toBe('Notes');
    expect(note.querySelector('.mica-priority-icon, .mica-status-icon')).toBeNull();
    // It has no priority, day or due date, only its title.
    expect(note.textContent?.trim()).toBe('Link to the spec');
    // Notes drag to change their order.
    expect(note.getAttribute('data-drag-id')).not.toBeNull();
    note.querySelector<HTMLButtonElement>('.open')!.click();
    expect(s.session.replica.tasks.get(s.ui.open!)?.title).toBe('Link to the spec');
    unmount(list);
  });

  it('says which tasks need a plan, shows them, and asks for it', async () => {
    const s = await screen();
    const r = s.session.replica;
    const open = [...r.tasks.values()].filter((t) => t.status && t.status !== 'done' && t.status !== 'canceled');
    for (const t of open) r.edit('task', t.id, { estimate: 30, do_on: '2020-01-02' });
    const target = document.createElement('div');
    document.body.append(target);
    s.ui.showInbox();
    s.ui.layout = 'list';
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();
    const button = (text: string) => [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === text);
    expect(target.textContent).not.toContain('no estimate or day');
    expect(button('Plan it')).toBeUndefined();
    // A day gone by is late.
    expect(target.querySelector('[data-task="i1"] .day .urgent')?.textContent).toBe('Jan 2020');

    r.edit('task', 'i1', { do_on: null });
    flushSync();
    expect(target.textContent).toContain('1 task has no estimate or day yet.');
    button('Show them')!.click();
    flushSync();
    expect(s.filters).toEqual({ day: ['unplanned'] });
    expect(s.tasks.map((t) => t.id)).toEqual(['i1']);
    expect(target.textContent).not.toContain('no estimate or day yet');
    button('Plan it')!.click();
    expect(planning.asked).toMatchObject({ id: 'i1', status: r.tasks.get('i1')!.status });
    expect(s.ui.open).toBeNull();
    planning.asked = null;
    unmount(list);
  });

  it('offers to clear the filters when they hide every task', async () => {
    const s = await screen();
    s.ui.showInbox();
    s.filter({ due: ['week'] });
    s.ui.layout = 'list';
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    expect(target.textContent).toContain('No cards match');
    target.querySelector<HTMLButtonElement>('.mica-empty-state button')!.click();
    flushSync();
    expect(s.filters).toEqual({});
    expect(target.textContent).toContain('Fix flaky test');
    unmount(list);
  });

  it('filters the Inbox from the bar, and says what is on', async () => {
    const s = await screen();
    s.ui.showInbox();
    s.ui.layout = 'list';
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();
    const chip = (kind: string) => target.querySelector<HTMLElement>(`[data-filter="${kind}"]`);
    const press = (el: HTMLElement) => (el.click(), flushSync());
    const pick = (name: string) =>
      press([...document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"]')].find((m) => m.textContent?.includes(name))!);
    // No spaces, so nothing to filter by there.
    expect([...target.querySelectorAll('[data-filter]')].map((c) => c.getAttribute('data-filter'))).toEqual(['status', 'priority', 'day', 'due', 'label']);
    expect(chip('status')!.textContent?.trim()).toBe('Status');

    press(chip('status')!);
    // Each status has its ring, and each priority its bars.
    expect(document.querySelectorAll('[role="menuitemcheckbox"] .mica-menu-icon .mica-status-icon')).toHaveLength(5);
    expect([...document.querySelectorAll('[role="menuitemcheckbox"]')].at(-1)!.textContent).toContain('No status');
    pick('Done');
    expect(s.filters).toEqual({ status: ['done'] });
    // The menu stays open for a second one.
    pick('In progress');
    expect(s.filters).toEqual({ status: ['done', 'in_progress'] });
    expect(chip('status')!.getAttribute('aria-label')).toBe('Status: In progress, Done');
    expect(s.tasks.map((t) => t.id)).toEqual(['i2']);
    const clearAll = () => [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Clear all');
    expect(clearAll()).toBeUndefined();

    s.filter({ ...s.filters, label: ['perf'] });
    flushSync();
    press(target.querySelector<HTMLButtonElement>('[aria-label="Clear Label"]')!);
    expect(Object.keys(s.filters)).toEqual(['status']);
    s.filter({ ...s.filters, label: ['perf'] });
    flushSync();
    press(clearAll()!);
    expect(s.filters).toEqual({});
    unmount(list);
  });

  it('nests subtasks under their parent, folds them, and can list them separately', async () => {
    const s = await screen();
    s.ui.showInbox();
    const kid = s.session.replica.create('task', { title: 'Write the repro', parent_id: 'i1', status: 'todo' });
    s.ui.groupBy = 'status';
    s.ui.layout = 'list';
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();

    // Folded away to start, with a count of the done ones.
    expect(target.querySelector(`[data-task="${kid}"]`)).toBeNull();
    const fold = () => target.querySelector<HTMLButtonElement>('[data-task="i1"] button.mica-tree-fold')!;
    fold().click();
    flushSync();
    // Under its parent, once, though its status isn't the parent's.
    expect(target.querySelectorAll(`[data-task="${kid}"]`)).toHaveLength(1);
    expect(target.querySelector(`[data-task="${kid}"]`)!.classList.contains('mica-tree-child')).toBe(true);
    expect(target.querySelector(`[data-task="${kid}"] .mica-parent-line`)).toBeNull();
    expect(target.querySelector('[data-task="i1"] .open small')?.textContent).toBe('0/1');

    fold().click();
    flushSync();
    expect(target.querySelector(`[data-task="${kid}"]`)).toBeNull();
    s.ui.highlight('i1');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }));
    flushSync();
    expect(target.querySelector(`[data-task="${kid}"]`)).not.toBeNull();

    // Done, it leaves for Done, under a quiet copy of its parent that opens the parent.
    s.session.replica.edit('task', kid, { status: 'done' });
    flushSync();
    expect(target.querySelector(`[data-task="${kid}"]`)).toBeNull();
    expect(target.querySelector('[data-task="i1"] button.mica-tree-fold')).toBeNull();
    const done = [...target.querySelectorAll<HTMLButtonElement>('button.mica-list-group-toggle')].find((b) => b.textContent?.includes('Done'))!;
    expect(done.querySelector('.mica-list-group-count')?.textContent?.trim()).toBe('2');
    done.click();
    flushSync();
    const copy = target.querySelector<HTMLElement>('[data-row="i1:done"]')!;
    expect(copy.textContent).toContain('Fix flaky test');
    expect(copy.classList.contains('muted')).toBe(true);
    expect(copy.dataset.task).toBeUndefined();
    expect(copy.querySelector('[aria-label^="Archive"], .due')).toBeNull();
    expect(copy.querySelector('.open small')?.textContent).toBe('1 done');
    copy.querySelector<HTMLButtonElement>('button.mica-tree-fold')!.click();
    flushSync();
    expect(target.querySelector(`[data-task="${kid}"]`)!.classList.contains('mica-tree-child')).toBe(true);
    copy.querySelector<HTMLButtonElement>('.open')!.click();
    flushSync();
    expect(s.ui.open).toBe('i1');
    // Only the row pressed is marked, not the task's own.
    expect(target.querySelector('[data-task="i1"] .open')!.getAttribute('aria-current')).toBeNull();
    s.ui.open = null;

    const group = [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.includes('Group: '))!;
    group.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find((m) => m.textContent?.includes('On their own'))!.click();
    flushSync();
    expect(s.ui.subtasks).toBe('separate');
    const line = target.querySelector<HTMLButtonElement>(`[data-task="${kid}"] .mica-parent-line`)!;
    expect(line.textContent).toContain('Fix flaky test');
    expect(line.getAttribute('aria-label')).toBe('Subtask of Fix flaky test');
    line.click();
    expect(s.ui.open).toBe('i1');
    s.ui.subtasks = 'nested';
    s.ui.save();
    // Done has finished opening, so unmounting cuts no motion short.
    await new Promise((r) => setTimeout(r, 300));
    unmount(list);
  });

  it('lines the rows up in columns on wide screens', async () => {
    const view = window as unknown as { happyDOM: { setViewport(v: { width: number; height: number }): void } };
    view.happyDOM.setViewport({ width: 1600, height: 900 });
    try {
      const s = await screen();
      const target = document.createElement('div');
      document.body.append(target);
      const list = mount(TaskList, { target, props: { screen: s } });
      flushSync();

      const head = target.querySelector<HTMLElement>('.mica-list-columns .mica-list-columns-head')!;
      expect([...head.children].map((c) => c.textContent)).toContain('Title');
      const row = target.querySelector<HTMLElement>('[data-task="i1"]')!;
      expect(row.classList).toContain('mica-column-row');
      expect(row.querySelector('.mica-column-row-cell.main')?.textContent?.trim()).toBe('Fix flaky test');
      expect(row.textContent).not.toContain('WRK-');
      expect(row.querySelector('[aria-label="Checklist 1 of 2 done"]')).not.toBeNull();

      row.querySelector<HTMLButtonElement>('.open')!.click();
      flushSync();
      expect(s.ui.open).toBe('i1');
      unmount(list);
    } finally {
      view.happyDOM.setViewport({ width: 1024, height: 768 });
    }
  });
});

describe('task list while loading', () => {
  it('shows mica skeleton rows until the tasks arrive', () => {
    localStorage.clear();
    const session = new Session({
      storage: localStorage,
      store: new MemoryStore(),
      api: new Api('', fakeServer().fetch),
      openStream: null,
      navigate: () => {},
    });
    const s = new Screen(session, new Ui(localStorage));
    const target = document.createElement('div');
    document.body.append(target);
    const list = mount(TaskList, { target, props: { screen: s } });
    flushSync();
    const loading = target.querySelector('.mica-skeleton-rows');
    expect(loading?.getAttribute('role')).toBe('status');
    expect(loading?.textContent).toContain('Loading your cards');
    unmount(list);
  });
});
