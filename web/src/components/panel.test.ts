// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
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
  const comp = mount(IssuePanel, { target, props: { screen, issue: session.replica.issues.get('i1')! } });
  flushSync();
  return { session, screen, target, comp };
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
    const status = target.querySelector<HTMLSelectElement>('#p-status')!;
    status.value = 'in_progress';
    status.dispatchEvent(new Event('change', { bubbles: true }));
    expect(session.replica.issues.get('i1')!.status).toBe('in_progress');

    const input = target.querySelector<HTMLInputElement>('input[aria-label="New sub-issue"]')!;
    input.value = 'Run the sweep';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const kids = [...session.replica.issues.values()].filter((i) => i.parent_id === 'i1');
    expect(kids.map((k) => k.title)).toEqual(['Run the sweep']);
    unmount(comp);
  });

  it("undoes an agent's change", async () => {
    const { target, session, comp } = await setup();
    const undo = [...target.querySelectorAll('button')].find((b) => b.textContent === 'Undo')!;
    undo.click();
    flushSync();
    expect(session.replica.issues.get('i1')!.priority).toBe(3);
    expect(target.textContent).not.toContain('Priority raised by claude');
    unmount(comp);
  });

  it('deletes with an undo note', async () => {
    const { target, session, screen, comp } = await setup();
    [...target.querySelectorAll('button')].find((b) => b.textContent === 'Delete issue')!.click();
    expect(session.replica.issues.get('i1')!.deleted).toBe(true);
    expect(screen.ui.toast?.text).toBe('Deleted WRK-41');
    screen.ui.toast!.undo!();
    expect(session.replica.issues.get('i1')!.deleted).toBe(false);
    unmount(comp);
  });
});
