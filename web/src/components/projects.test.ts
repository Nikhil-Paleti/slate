// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { field } from '../lib/test/field';
import { pick } from '../lib/test/pick';
import { Ui } from '../lib/ui.svelte';
import ProjectsPage from './ProjectsPage.svelte';
import TaskList from './TaskList.svelte';
import { lastToast } from '../lib/test/toast';

const newProject = (root: ParentNode) =>
  [...root.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.querySelector('.mica-button-text')?.textContent?.trim() === 'New project')!;

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'task' | 'project' | 'timeentry', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) });
  };
  put('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  put('project', 'q1', { space_id: 'w', name: 'Q1 planning', description: '# Set the **goals**', status: 'active', position: 'h' });
  put('task', 'a', { space_id: 'w', project_id: 'q1', title: 'One', status: 'done' });
  put('task', 'b', { space_id: 'w', project_id: 'q1', title: 'Two', status: 'todo' });
  put('task', 'c', { space_id: 'w', project_id: 'q1', title: 'Three', status: 'canceled' });
  put('timeentry', 'e1', { task_id: 'b', ended_at: 1_800_000_000_000, started_at: 1_800_000_000_000 - 45 * 60_000 });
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
  return { session, ui, screen, target, comp };
}

/** Picks a status from a project row's menu. */
function setStatus(root: HTMLElement, name: string, status: string) {
  root.querySelector<HTMLButtonElement>(`button[aria-label="More for ${name}"]`)!.click();
  flushSync();
  [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find((m) => m.textContent?.includes(status))!.click();
  flushSync();
}

describe('projects page', () => {
  it('shows each project with its progress and opens it', async () => {
    const { target, ui, comp } = await setup();
    const card = target.querySelector('.project')!;
    expect(card.textContent).toContain('Q1 planning');
    expect(card.textContent).toContain('Set the goals');
    expect(card.textContent).toContain('50%');
    expect(card.textContent).toContain('1 of 2 done');
    // Spaced like the rest of the line, not "done· 45m".
    expect(card.querySelector('.nums')!.textContent!.replace(/\s+/g, ' ').trim()).toBe('50% · 1 of 2 done · 45m tracked');
    card.querySelector<HTMLButtonElement>('.open')!.click();
    expect(ui.project).toBe('q1');
    expect(ui.page).toBe('tasks');
    unmount(comp);
  });

  it('groups open projects by interest, with No interest last', async () => {
    const { session, target, comp } = await setup();
    const r = session.replica;
    const titles = () => [...target.querySelectorAll('.mica-list-group-title')].map((t) => t.textContent?.trim());
    expect(titles()).toEqual(['Open']);
    r.edit('interest', 'k', { name: 'Kernels', state: 'active', position: 'b' });
    r.edit('interest', 'rl', { name: 'RL', state: 'active', position: 'a' });
    r.edit('interest', 'old', { name: 'Gone', state: 'active', deleted: true });
    r.edit('project', 'flash', { space_id: 'w', name: 'Flash attention', interest_id: 'k', status: 'active', position: 'a' });
    r.edit('project', 'cart', { space_id: 'w', name: 'Cartpole', interest_id: 'rl', status: 'active', position: 'b' });
    r.edit('project', 'lost', { space_id: 'w', name: 'Leftover', interest_id: 'old', status: 'active', position: 'c' });
    flushSync();
    expect(titles()).toEqual(['RL', 'Kernels', 'No interest']);
    const names = [...target.querySelectorAll('.project .name')].map((n) => n.textContent);
    expect(names).toEqual(['Cartpole', 'Flash attention', 'Leftover', 'Q1 planning']);
    unmount(comp);
  });

  it('adds a project and changes a status', async () => {
    const { target, session, comp } = await setup();
    newProject(target).click();
    flushSync();
    const input = field(document, 'Project name');
    input.value = 'Hiring';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('[role="dialog"] form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect([...target.querySelectorAll('.project .name')].map((n) => n.textContent)).toEqual(['Q1 planning', 'Hiring']);
    const empty = target.querySelectorAll('.project')[1]!;
    expect(empty.querySelector('.nums')!.textContent!.trim()).toBe('No tasks yet');
    // The project's folder leads the row, not a ring that reads as a spinner; the words give the progress.
    expect(empty.querySelector('.mica-progress-bar, .mica-progress-ring')).toBeNull();
    expect(empty.querySelector('.hue .mica-icon')).not.toBeNull();
    expect(target.querySelector('button[aria-label^="Status of"]')).toBeNull();

    setStatus(target, 'Q1 planning', 'Paused');
    expect(session.replica.projects.get('q1')!.status).toBe('paused');
    expect(target.querySelector('.project .status')?.textContent).toBe('Paused');
    unmount(comp);
  });

  it('adds a project from All spaces into the chosen space', async () => {
    const { target, session, ui, comp } = await setup();
    ui.showSpace('all');
    ui.showProjects();
    flushSync();
    newProject(target).click();
    flushSync();
    const input = field(document, 'Project name');
    input.value = 'Garden';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('[role="dialog"] form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    const made = [...session.replica.projects.values()].find((p) => p.name === 'Garden')!;
    expect(made.space_id).toBe('w');
    unmount(comp);
  });

  it('puts a new project under the interest whose page asked for it, or the one picked', async () => {
    const { target, session, ui, comp } = await setup();
    const r = session.replica;
    r.edit('interest', 'k', { name: 'Kernels', state: 'active', position: 'a' });
    r.edit('interest', 'rl', { name: 'RL', state: 'active', position: 'b' });
    const add = (name: string) => {
      const input = field(document, 'Project name');
      input.value = name;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      document.querySelector('[role="dialog"] form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
      flushSync();
      return [...r.projects.values()].find((p) => p.name === name)!;
    };
    // From Kernels' page, New project starts under Kernels.
    ui.showInterest('k');
    ui.create('project');
    flushSync();
    expect(add('Flash attention').interest_id).toBe('k');
    // From the Projects page it starts with none, and the picker sets one.
    newProject(target).click();
    flushSync();
    const interest = [...document.querySelectorAll<HTMLElement>('[role="dialog"] button')].find((b) => b.textContent?.trim() === 'None')!;
    pick(interest, 'RL');
    expect(add('Cartpole').interest_id).toBe('rl');
    unmount(comp);
  });

  it('saves Edit project as each field changes, with Done to close', async () => {
    const { target, session, comp } = await setup();
    session.replica.edit('interest', 'k', { name: 'Kernels', state: 'active', position: 'a' });
    target.querySelector<HTMLButtonElement>('button[aria-label="More for Q1 planning"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => m.textContent?.includes('Edit'))!.click();
    flushSync();
    const dialog = document.querySelector('.edit')!.closest('[role="dialog"]')!;
    const buttons = () => [...dialog.querySelectorAll('button')].map((b) => b.textContent?.trim());
    expect(buttons()).toContain('Done');
    expect(buttons()).not.toContain('Cancel');
    // The description is edited above the project's tasks, not here.
    expect(dialog.querySelector('textarea')).toBeNull();
    const name = document.querySelector<HTMLInputElement>('.edit input')!;
    name.value = 'Q1 goals';
    name.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(session.replica.projects.get('q1')!.name).toBe('Q1 goals');
    pick([...dialog.querySelectorAll<HTMLElement>('button')].find((b) => b.textContent?.trim() === 'None')!, 'Kernels');
    expect(session.replica.projects.get('q1')!.interest_id).toBe('k');
    unmount(comp);
  });

  it('edits, deletes and restores a project, and folds closed ones away', async () => {
    const { target, session, ui, comp } = await setup();
    target.querySelector<HTMLButtonElement>('button[aria-label="More for Q1 planning"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => m.textContent?.includes('Edit'))!.click();
    flushSync();
    const name = document.querySelector<HTMLInputElement>('.edit input')!;
    name.value = 'Q1 goals';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('.edit')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    flushSync();
    expect(session.replica.projects.get('q1')!.name).toBe('Q1 goals');

    setStatus(target, 'Q1 goals', 'Done');
    expect(target.querySelector('.project')).toBeNull();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.replace(/\s+/g, '') === 'Closed1')!.click();
    flushSync();
    expect(target.querySelector('.project')!.textContent).toContain('Q1 goals');
    // Let the group finish sliding open before the delete takes it away.
    await new Promise((r) => setTimeout(r, 200));

    target.querySelector<HTMLButtonElement>('button[aria-label="More for Q1 goals"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => m.textContent?.includes('Delete'))!.click();
    flushSync();
    expect(session.replica.projects.get('q1')!.deleted).toBe(true);
    lastToast()!.undo!();
    expect(session.replica.projects.get('q1')!.deleted).toBe(false);
    unmount(comp);
  });

  it('opens New project when asked from elsewhere, and offers it when empty', async () => {
    const { target, session, ui, comp } = await setup();
    ui.create('project');
    flushSync();
    expect(ui.creating).toBeNull();
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('New project');

    session.replica.edit('project', 'q1', { deleted: true });
    flushSync();
    expect(target.textContent).toContain('No projects yet');
    expect(target.querySelector('.mica-empty-state')!.textContent).toContain('New project');
    unmount(comp);
  });

  it('remembers the page across reloads', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    new Ui(storage).showProjects();
    expect(new Ui(storage).page).toBe('projects');
  });
});

describe('project page', () => {
  it('shows the description in full, on desktop and phone', async () => {
    for (const phone of [false, true]) {
      const { ui, screen, comp } = await setup();
      unmount(comp);
      ui.showProject('q1');
      // A project page opens on its canvas; the description heads its list.
      ui.layout = 'list';
      const target = document.createElement('div');
      document.body.append(target);
      const list = mount(TaskList, { target, props: { screen, phone } });
      flushSync();
      const about = target.querySelector('.project-header')!;
      expect(about.querySelector('.mica-prose h1')?.textContent).toBe('Set the goals');
      // The old notes list and pinned links are gone; notes are tasks now.
      expect(about.querySelector('.note, .pinned')).toBeNull();
      unmount(list);
      target.remove();
    }
  });
});

describe('archiving a project', () => {
  it('asks first while it has open tasks, then folds it into Archived', async () => {
    const { target, session, comp } = await setup();
    target.querySelector<HTMLButtonElement>('button[aria-label="More for Q1 planning"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) => m.textContent?.trim() === 'Archive')!.click();
    flushSync();
    const confirm = [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Archive project');
    expect(confirm, 'open task Two goes with it, so it asks').toBeTruthy();
    confirm!.click();
    flushSync();
    // Let the dialog finish closing before the page goes.
    await new Promise((r) => setTimeout(r, 400));
    expect(session.replica.projects.get('q1')!.archived_at).not.toBeNull();
    expect(target.querySelector('.project')).toBeNull();
    const group = [...target.querySelectorAll('.mica-list-group')].find((g) => g.textContent?.includes('Archived'));
    expect(group?.textContent).toContain('1');

    group!.querySelector<HTMLButtonElement>('button')!.click();
    flushSync();
    await new Promise((r) => setTimeout(r, 400));
    const unarchive = [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Unarchive');
    unarchive!.click();
    flushSync();
    expect(session.replica.projects.get('q1')!.archived_at).toBeNull();
    expect(target.querySelector('.project')).not.toBeNull();
    await new Promise((r) => setTimeout(r, 400));
    unmount(comp);
  });
});
