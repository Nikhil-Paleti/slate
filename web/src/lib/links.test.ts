import { describe, expect, it } from 'vitest';
import { addLink, linkId, linksOf, removeLink } from './links';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

describe('links', () => {
  it('works out ids the way the server does', () => {
    // From the server's stable_id (src/engine.rs).
    expect(linkId('a', 'b', 'blocks')).toBe('link_c98f124ca73ffb58e08589384770391f');
    expect(linkId('b', 'a', 'relates')).toBe('link_8348be581aa954944a22b139bc104b21');
    expect(
      linkId('0193f2a1-7c4e-7b8a-9e2f-3c5d6e7f8a9b', '0193f2a1-7c4e-7b8a-9e2f-3c5d6e7f8a9c', 'source'),
    ).toBe('link_ec1adcff570e438fed998abab10f4084');
  });

  it('links two tasks from either side, once, and removes the link', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const sand = r.create('task', { space_id: 's', title: 'Sand the doors' });
    const paint = r.create('task', { space_id: 's', title: 'Paint the doors' });
    const id = addLink(r, paint, sand, 'blocked_by');
    expect(r.links.get(id!)).toMatchObject({ from_id: sand, to_id: paint, kind: 'blocks' });
    expect(addLink(r, sand, paint, 'blocks')).toBe(id);
    expect(addLink(r, sand, sand, 'relates')).toBeNull();

    const fromSand = linksOf(r.links.values(), r.tasks, sand);
    expect(fromSand.map((l) => [l.role, l.other.title])).toEqual([['blocks', 'Paint the doors']]);
    expect(linksOf(r.links.values(), r.tasks, paint)[0]!.role).toBe('blocked_by');

    removeLink(r, r.links.get(id!)!);
    expect(linksOf(r.links.values(), r.tasks, sand)).toEqual([]);
    expect(addLink(r, sand, paint, 'blocks')).toBe(id);
    expect(r.links.get(id!)?.deleted).toBe(false);
  });

  it('leaves out links to deleted tasks', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const a = r.create('task', { space_id: 's', title: 'A' });
    const b = r.create('task', { space_id: 's', title: 'B' });
    addLink(r, a, b, 'relates');
    r.edit('task', b, { deleted: true });
    expect(linksOf(r.links.values(), r.tasks, a)).toEqual([]);
  });
});
