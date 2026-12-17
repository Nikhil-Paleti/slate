// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import { Api } from '../lib/api';
import { MemoryStore } from '../lib/persist';
import { Screen } from '../lib/screen.svelte';
import { Session } from '../lib/session.svelte';
import { fakeServer, hlc } from '../lib/test/fake-server';
import { Ui } from '../lib/ui.svelte';
import PinnedLinks from './PinnedLinks.svelte';

describe('pinned links', () => {
  it('shows pinned links as chips that open in a new tab, and unpins one', async () => {
    const server = fakeServer();
    let t = 1000;
    const put = (entity: 'space' | 'project' | 'note', id: string, fields: Record<string, unknown>) => {
      for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: hlc(t++) }, 'Nikhil');
    };
    put('space', 'p', { name: 'Personal', key: 'PER', position: 'a' });
    put('project', 'q', { space_id: 'p', name: 'Blender', status: 'active', position: 'a' });
    put('note', 'n1', { project_id: 'q', text: 'Donut tutorial', url: 'https://example.com/donut', pinned: true, position: 'i' });
    put('note', 'n2', { project_id: 'q', text: 'Manual', url: 'https://docs.example.org', position: 'r' });
    put('note', 'n3', { project_id: 'q', text: 'No link', pinned: true, position: 'z' });
    const session = new Session({ storage: localStorage, store: new MemoryStore(), api: new Api('', server.fetch), openStream: null, navigate: () => {} });
    await session.open();
    const screen = new Screen(session, new Ui(localStorage));
    const target = document.createElement('div');
    document.body.append(target);
    const comp = mount(PinnedLinks, { target, props: { screen, owner: { project_id: 'q' } } });
    flushSync();

    const links = [...target.querySelectorAll<HTMLAnchorElement>('nav a')];
    expect(links.map((a) => a.href)).toEqual(['https://example.com/donut']);
    expect(links[0]!.target).toBe('_blank');
    expect(links[0]!.rel).toBe('noopener noreferrer');
    expect(links[0]!.textContent).toContain('Donut tutorial');

    target.querySelector<HTMLButtonElement>('[aria-label="Unpin Donut tutorial"]')!.click();
    flushSync();
    expect(session.replica.notes.get('n1')).toMatchObject({ pinned: false, deleted: false });
    expect(target.querySelector('nav')).toBeNull();
    unmount(comp);
  });
});
