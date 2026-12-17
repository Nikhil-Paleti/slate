// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { notesOf } from '../lib/notes';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import Notes from './Notes.svelte';

async function setup() {
  const server = fakeServer();
  let t = 1000;
  const put = (entity: 'space' | 'project' | 'note', id: string, fields: Record<string, unknown>) => {
    for (const [field, value] of Object.entries(fields)) {
      server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil');
    }
  };
  put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
  put('project', 'q', { space_id: 'p', name: 'Blender', status: 'active', position: 'a' });
  put('note', 'n1', { project_id: 'q', text: 'Donut tutorial', url: 'https://example.com/donut', position: 'i' });
  put('note', 'n2', { project_id: 'q', text: 'Try sculpting', position: 'r' });
  put('note', 'n3', { project_id: 'q', text: 'Old idea', done: true, position: 'z' });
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
  const comp = mount(Notes, { target, props: { screen, owner: { project_id: 'q' } } });
  flushSync();
  const texts = () => notesOf(session.replica.notes.values(), { project_id: 'q' }).map((n) => n.text);
  return { session, screen, target, comp, texts };
}

function field(target: HTMLElement, name: string): HTMLInputElement {
  const l = [...target.querySelectorAll('label')].find((l) => l.textContent?.trim() === name)!;
  return target.querySelector<HTMLInputElement>(`#${CSS.escape(l.htmlFor)}`)!;
}

function type(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

const submit = (input: HTMLInputElement) => input.closest('form')!.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));

describe('notes list', () => {
  it('shows open notes with their links, and done ones folded', async () => {
    const { target, comp } = await setup();
    const boxes = [...target.querySelectorAll('.note [role="checkbox"]')].map((b) => b.getAttribute('aria-label'));
    expect(boxes).toEqual(['Donut tutorial', 'Try sculpting']);
    const a = target.querySelector<HTMLAnchorElement>('.note a[href="https://example.com/donut"]')!;
    expect(a.target).toBe('_blank');
    expect(a.rel).toContain('noreferrer');
    expect(target.textContent).toContain('Done');
    unmount(comp);
  });

  it('adds a note with a link, and refuses a bad link', async () => {
    const { target, comp, texts, session } = await setup();
    type(field(target, 'New note'), 'Read the manual');
    type(field(target, "New note's link"), 'two words');
    submit(field(target, 'New note'));
    flushSync();
    expect(texts()).not.toContain('Read the manual');
    expect(target.textContent).toContain('Only web links');

    type(field(target, "New note's link"), 'docs.blender.org');
    submit(field(target, 'New note'));
    flushSync();
    const added = [...session.replica.notes.values()].find((n) => n.text === 'Read the manual')!;
    expect(added.url).toBe('https://docs.blender.org');
    expect(added.project_id).toBe('q');
    expect(field(target, 'New note').value).toBe('');
    unmount(comp);
  });

  it('ticks a note and removes one with undo', async () => {
    const { target, comp, session, screen, texts } = await setup();
    target.querySelector<HTMLElement>('[role="checkbox"][aria-label="Try sculpting"]')!.click();
    flushSync();
    expect(session.replica.notes.get('n2')!.done).toBe(true);

    target.querySelector<HTMLElement>('[aria-label="More for Donut tutorial"]')!.click();
    flushSync();
    const item = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].filter((m) => m.textContent?.includes('Remove')).at(-1)!;
    item.click();
    flushSync();
    expect(texts()).not.toContain('Donut tutorial');
    expect(screen.ui.toast?.text).toBe('Removed “Donut tutorial”');
    screen.ui.toast!.undo!();
    flushSync();
    expect(texts()).toContain('Donut tutorial');
    unmount(comp);
  });

  it('edits a note and pins its link', async () => {
    const { target, comp, session } = await setup();
    const pick = (row: string, label: string) => {
      target.querySelector<HTMLElement>(`[aria-label="More for ${row}"]`)!.click();
      flushSync();
      [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].filter((m) => m.textContent?.includes(label)).at(-1)!.click();
      flushSync();
    };
    pick('Donut tutorial', 'Pin to top');
    expect(session.replica.notes.get('n1')!.pinned).toBe(true);

    pick('Try sculpting', 'Edit');
    type(field(target, 'Note text'), 'Try sculpting a head');
    type(field(target, 'Note link'), 'https://example.com/sculpt');
    submit(field(target, 'Note text'));
    flushSync();
    const n2 = session.replica.notes.get('n2')!;
    expect([n2.text, n2.url]).toEqual(['Try sculpting a head', 'https://example.com/sculpt']);
    expect(target.querySelector('form.edit')).toBeNull();
    unmount(comp);
  });

  it('makes a note a task, with undo', async () => {
    const { target, comp, session, screen, texts } = await setup();
    target.querySelector<HTMLElement>('[aria-label="More for Try sculpting"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].filter((m) => m.textContent?.includes('Make it a task')).at(-1)!.click();
    flushSync();
    const task = [...session.replica.tasks.values()].find((t) => t.title === 'Try sculpting')!;
    expect(task).toMatchObject({ project_id: 'q', space_id: 'p', status: 'backlog' });
    expect(texts()).not.toContain('Try sculpting');
    expect(screen.ui.toast?.text).toBe('Made “Try sculpting” a task in Personal');
    screen.ui.toast!.undo!();
    flushSync();
    expect(session.replica.tasks.get(task.id)!.deleted).toBe(true);
    expect(texts()).toContain('Try sculpting');
    unmount(comp);
  });
});
