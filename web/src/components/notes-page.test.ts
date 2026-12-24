// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { pageNotes } from '../lib/notes-page';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import NotesPage from './NotesPage.svelte';

async function setup() {
  const server = fakeServer();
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
  const r = session.replica;
  r.edit('space', 'home', { name: 'Home', state: 'active' });
  r.edit('topic', 'shed', { name: 'Shed', space_id: 'home' });
  r.edit('task', 'a', { title: 'Roof plan', status: null, topic_id: 'shed', position: 'b', notes_position: 'g' });
  r.edit('task', 'b', { title: 'Paint colors', status: null, topic_id: 'shed', position: 'a', notes_position: 'n' });
  r.edit('task', 'c', { title: 'Seed list', status: null, space_id: 'home', notes_position: 'u' });
  r.edit('task', 'x', { title: 'Old link', status: null, space_id: 'home', archived_at: 5 });
  r.edit('task', 't', { title: 'Mow the lawn', status: 'todo', space_id: 'home' });
  const ui = new Ui(localStorage);
  const screen = new Screen(session, ui);
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(NotesPage, { target, props: { screen } });
  flushSync();
  const close = () => {
    unmount(comp);
    target.remove();
  };
  return { ui, session, target, close };
}

const rows = (target: HTMLElement) => [...target.querySelectorAll<HTMLElement>('[data-task]')].map((e) => e.dataset.task);
const press = (key: string, shiftKey = false) => {
  window.dispatchEvent(new KeyboardEvent('keydown', { key, shiftKey, bubbles: true }));
  flushSync();
};

describe('notes page', () => {
  it('lists every note that isn’t archived, in its own order', async () => {
    const { target, close } = await setup();
    expect(rows(target)).toEqual(['a', 'b', 'c']);
    expect(target.textContent).toContain('Shed');
    close();
  });

  it('moves the highlighted note with Shift and an arrow, and leaves the topic’s order alone', async () => {
    const { ui, session, target, close } = await setup();
    press('j');
    expect(ui.highlighted).toBe('a');
    press('ArrowDown', true);
    expect(rows(target)).toEqual(['b', 'a', 'c']);
    press('ArrowDown', true);
    expect(rows(target)).toEqual(['b', 'c', 'a']);
    press('ArrowDown', true);
    expect(rows(target)).toEqual(['b', 'c', 'a']);
    expect([session.replica.tasks.get('a')!.position, session.replica.tasks.get('b')!.position]).toEqual(['b', 'a']);
    press('k');
    press('Enter');
    expect(ui.open).toBe('c');
    close();
  });

  it('puts notes never moved there first, newest first', () => {
    const note = (id: string, created: number, notes_position = '') =>
      ({ id, created, notes_position, status: null, deleted: false, archived_at: null, topic_id: null, space_id: null }) as never;
    const none = { topics: new Map(), spaces: new Map(), moreSpaces: new Map() };
    const order = pageNotes([note('old', 1), note('moved', 2, 'm'), note('new', 3)], none).map((n) => n.id);
    expect(order).toEqual(['new', 'old', 'moved']);
  });
});
