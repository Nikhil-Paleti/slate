// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { toISODate } from 'mica';
import { describe, expect, it, vi } from 'vitest';
import { addSubIssue } from '../lib/actions';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { choose, pick } from '../lib/test/pick';
import { Ui } from '../lib/ui.svelte';
import IssuePanel from './IssuePanel.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'issue' | 'label', id: string, fields: Record<string, unknown>, agent?: string) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil', agent);
    }
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('label', 'perf', { space_id: 'w', name: 'perf', color: '#4b4acf' });
  put('issue', 'i1', {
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
  put('issue', 'i1', { priority: 1 }, 'claude');
  await session.sync.cycle();
  const screen = new Screen(session, new Ui(localStorage));
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(IssuePanel, {
    target,
    props: {
      screen,
      get issue() {
        return session.replica.issues.get('i1')!;
      },
    },
  });
  flushSync();
  // mica's Sheet draws itself at the end of the page, not in the target.
  return { session, screen, target: sheet(), comp };
}

/** The open issue panel: the newest one, when another is still on the page. */
function sheet(): HTMLElement {
  return [...document.querySelectorAll<HTMLElement>('.issue-panel')].at(-1)!;
}

/** The text field with this label. */
function field(target: HTMLElement, name: string): HTMLInputElement {
  const label = [...target.querySelectorAll('label')].find((l) => l.textContent?.trim() === name)!;
  return target.querySelector<HTMLInputElement>(`#${CSS.escape(label.htmlFor)}`)!;
}

describe('issue panel', () => {
  it('shows the issue with its description rendered safely', async () => {
    const { target, comp } = await setup();
    expect(target.querySelector('h3')?.textContent).toBe('Goal');
    expect(target.querySelector('.md strong')?.textContent).toBe('one page');
    expect(target.querySelector('.md script')).toBeNull();
    expect(target.textContent).toContain('WRK-41');
    expect(target.textContent).toContain('Priority raised by claude');
    unmount(comp);
  });

  it('edits status and adds a sub-issue', async () => {
    const { target, session, comp } = await setup();
    expect(target.querySelector('label[for="p-status"]')?.textContent?.trim()).toBe('Status');
    pick(target.querySelector<HTMLElement>('#p-status')!, 'In progress');
    expect(session.replica.issues.get('i1')!.status).toBe('in_progress');

    const input = field(target, 'New sub-issue');
    input.value = 'Run the sweep';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.closest('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const kids = [...session.replica.issues.values()].filter((i) => i.parent_id === 'i1');
    expect(kids.map((k) => k.title)).toEqual(['Run the sweep']);
    unmount(comp);
  });

  it('edits the description and title in place', async () => {
    const { target, session, comp } = await setup();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Edit description')!.click();
    flushSync();
    const area = target.querySelector<HTMLTextAreaElement>('textarea')!;
    area.value = 'Done by Friday';
    area.dispatchEvent(new Event('input', { bubbles: true }));
    area.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(session.replica.issues.get('i1')!.description).toBe('Done by Friday');
    expect(target.querySelector('.md')?.textContent).toBe('Done by Friday');

    const title = target.querySelector<HTMLInputElement>('input[type="text"]')!;
    expect(title.labels?.[0]?.textContent).toBe('Title');
    title.value = 'Profile the full sweep';
    title.dispatchEvent(new Event('change', { bubbles: true }));
    expect(session.replica.issues.get('i1')!.title).toBe('Profile the full sweep');
    unmount(comp);
  });

  it('adds a label from the picker and removes it from its badge', async () => {
    const { target, session, comp } = await setup();
    const add = target.querySelector<HTMLInputElement>('input[aria-label="Add label"]')!;
    add.click();
    flushSync();
    choose([...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.trim() === 'perf')!);
    expect(session.replica.issues.get('i1')!.labels).toEqual(['perf']);
    expect(target.querySelector('input[aria-label="Add label"]')).toBeNull();

    target.querySelector<HTMLButtonElement>('[aria-label="Remove perf"]')!.click();
    flushSync();
    expect(session.replica.issues.get('i1')!.labels).toEqual([]);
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
    expect(session.replica.issues.get('i1')!.due).toBe(toISODate(new Date()));

    target.querySelector<HTMLButtonElement>('#p-due')!.click();
    flushSync();
    shortcut('Clear').click();
    flushSync();
    expect(session.replica.issues.get('i1')!.due).toBeNull();
    unmount(comp);
  });

  it('shows sub-issue progress, ticks one done and links back to the parent', async () => {
    const { target, session, screen, comp } = await setup();
    const kid = addSubIssue(session.replica, session.replica.issues.get('i1')!, 'Run the sweep')!;
    const other = addSubIssue(session.replica, session.replica.issues.get('i1')!, 'Write it up')!;
    flushSync();
    expect(target.querySelector('[aria-label="Sub-issues of WRK-41"]')).not.toBeNull();
    expect(target.textContent).toContain('0 of 2 done');

    target.querySelector<HTMLElement>('[role="checkbox"][aria-label="Run the sweep"]')!.click();
    flushSync();
    expect(session.replica.issues.get(kid)!.status).toBe('done');
    expect(target.textContent).toContain('1 of 2 done');

    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Write it up')!.click();
    expect(screen.ui.open).toBe(other);
    unmount(comp);

    const child = document.createElement('div');
    document.body.append(child);
    const sub = mount(IssuePanel, { target: child, props: { screen, issue: session.replica.issues.get(kid)! } });
    flushSync();
    expect(sheet().textContent).not.toContain('Sub-issues');
    sheet().querySelector<HTMLButtonElement>('[aria-label="Sub-task of WRK-41, Profile the sweep"]')!.click();
    expect(screen.ui.open).toBe('i1');
    unmount(sub);
  });

  it("undoes an agent's change", async () => {
    const { target, session, comp } = await setup();
    const undo = [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Undo')!;
    undo.click();
    flushSync();
    expect(session.replica.issues.get('i1')!.priority).toBe(3);
    expect(target.textContent).not.toContain('Priority raised by claude');
    unmount(comp);
  });

  it('closes on Escape, but Escape in a field only leaves the field', async () => {
    const { target, screen, comp } = await setup();
    screen.ui.open = 'i1';
    const title = target.querySelector<HTMLInputElement>('input[type="text"]')!;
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
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Delete issue')!.click();
    expect(session.replica.issues.get('i1')!.deleted).toBe(true);
    expect(screen.ui.toast?.text).toBe('Deleted WRK-41');
    screen.ui.toast!.undo!();
    expect(session.replica.issues.get('i1')!.deleted).toBe(false);
    unmount(comp);
  });
});
