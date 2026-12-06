// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import ProjectsPage from './ProjectsPage.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'issue' | 'project' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('project', 'q1', { space_id: 'w', name: 'Q1 planning', description: '# Set the **goals**', status: 'active', position: 'h' });
  put('issue', 'a', { space_id: 'w', project_id: 'q1', title: 'One', status: 'done' });
  put('issue', 'b', { space_id: 'w', project_id: 'q1', title: 'Two', status: 'todo' });
  put('issue', 'c', { space_id: 'w', project_id: 'q1', title: 'Three', status: 'canceled' });
  put('timeentry', 'e1', { issue_id: 'b', ended_at: 1_800_000_000_000, started_at: 1_800_000_000_000 - 45 * 60_000 });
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
  ui.showProjects();
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(ProjectsPage, { target, props: { screen } });
  flushSync();
  return { session, ui, target, comp };
}

describe('projects page', () => {
  it('shows each project with its progress and opens it', async () => {
    const { target, ui, comp } = await setup();
    const card = target.querySelector('.card')!;
    expect(card.textContent).toContain('Q1 planning');
    expect(card.textContent).toContain('Set the goals');
    expect(card.textContent).toContain('50%');
    expect(card.textContent).toContain('1 of 2 done');
    expect(card.textContent).toContain('45m tracked');
    card.querySelector<HTMLButtonElement>('.open')!.click();
    expect(ui.project).toBe('q1');
    expect(ui.page).toBe('issues');
    unmount(comp);
  });

  it('adds a project and changes a status', async () => {
    const { target, session, comp } = await setup();
    [...target.querySelectorAll('button')].find((b) => b.textContent === 'New project')!.click();
    flushSync();
    const input = target.querySelector<HTMLInputElement>('input[aria-label="Project name"]')!;
    input.value = 'Hiring';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect([...target.querySelectorAll('.card .name')].map((n) => n.textContent)).toEqual(['Q1 planning', 'Hiring']);

    const select = target.querySelector<HTMLSelectElement>('select')!;
    select.value = 'paused';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    expect(session.replica.projects.get('q1')!.status).toBe('paused');
    unmount(comp);
  });

  it('remembers the page across reloads', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    new Ui(storage).showProjects();
    expect(new Ui(storage).page).toBe('projects');
  });
});
