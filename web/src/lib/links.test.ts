import { describe, expect, it } from 'vitest';
import { addLink, linkId, linksOf, removeLinks } from './links';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { Api } from './api';
import { Sync } from './sync.svelte';
import { fakeServer } from './test/fake-server';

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
    const sand = r.create('task', { title: 'Sand the doors', status: 'todo' });
    const paint = r.create('task', { title: 'Paint the doors', status: 'todo' });
    const id = addLink(r, paint, sand, 'blocked_by');
    expect(r.links.get(id!)).toMatchObject({ from_id: sand, to_id: paint, kind: 'blocks' });
    expect(addLink(r, sand, paint, 'blocks')).toBe(id);
    expect(addLink(r, sand, sand, 'relates')).toBeNull();

    const fromSand = linksOf(r.links.values(), r.tasks, sand);
    expect(fromSand.map((l) => [l.role, l.other.title])).toEqual([['blocks', 'Paint the doors']]);
    expect(linksOf(r.links.values(), r.tasks, paint)[0]!.role).toBe('blocked_by');

    const undo = removeLinks(r, fromSand[0]!.links);
    expect(linksOf(r.links.values(), r.tasks, sand)).toEqual([]);
    undo();
    expect(linksOf(r.links.values(), r.tasks, sand)).toHaveLength(1);
    removeLinks(r, fromSand[0]!.links);
    expect(addLink(r, sand, paint, 'blocks')).toBe(id);
    expect(r.links.get(id!)?.deleted).toBe(false);
  });

  it('gives two tasks one connection', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.edit('task', 'a', { title: 'A', status: 'todo' });
    r.edit('task', 'b', { title: 'B', status: 'todo' });
    const shown = () => linksOf(r.links.values(), r.tasks, 'a').map((l) => [l.other.id, l.role, l.links.length]);
    addLink(r, 'a', 'b', 'relates');
    addLink(r, 'a', 'b', 'blocked_by');
    expect(shown()).toEqual([['b', 'blocked_by', 1]]);
    addLink(r, 'a', 'b', 'blocks');
    expect(shown()).toEqual([['b', 'blocks', 1]]);
    addLink(r, 'b', 'a', 'relates');
    expect(shown()).toEqual([['b', 'relates', 1]]);

    // "Led to", from before, reads as related. Blocking wins over it.
    r.edit('link', 'old', { from_id: 'a', to_id: 'b', kind: 'source' });
    expect(shown()).toEqual([['b', 'relates', 2]]);
    r.edit('link', 'far', { from_id: 'b', to_id: 'a', kind: 'blocks' });
    expect(shown()).toEqual([['b', 'blocked_by', 3]]);
    removeLinks(r, linksOf(r.links.values(), r.tasks, 'a')[0]!.links);
    expect(shown()).toEqual([]);
  });

  it('leaves out links to deleted tasks', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const a = r.create('task', { title: 'A', status: 'todo' });
    const b = r.create('task', { title: 'B', status: 'todo' });
    addLink(r, a, b, 'relates');
    r.edit('task', b, { deleted: true });
    expect(linksOf(r.links.values(), r.tasks, a)).toEqual([]);
  });

  it('makes the same link on two offline devices, which sync to one row', async () => {
    const server = fakeServer();
    const device = (name: string) => {
      const r = new Replica(new MemoryStore(), name);
      const sync = new Sync(r, new Api('', server.fetch), { signedOut: () => {}, problem: () => {}, outdated: () => {} }, null);
      r.onLocalEdit = null;
      return { r, sync };
    };
    const mac = device('web-mac00001');
    const phone = device('web-phone001');
    for (const d of [mac, phone]) {
      d.r.edit('task', 'a', { title: 'Read', status: 'todo' });
      d.r.edit('task', 'b', { title: 'Try', status: 'todo' });
    }
    // Offline, each links them from its own end.
    const one = addLink(mac.r, 'b', 'a', 'relates');
    const two = addLink(phone.r, 'a', 'b', 'relates');
    expect(one).toBe(two);
    for (const d of [mac, phone, mac]) await d.sync.cycle();
    for (const d of [mac, phone]) {
      expect([...d.r.links.values()]).toEqual([
        expect.objectContaining({ id: one, from_id: 'a', to_id: 'b', kind: 'relates', deleted: false }),
      ]);
    }
    // One removes it, then the other puts it back: the newest wins on both.
    removeLinks(mac.r, [mac.r.links.get(one!)!]);
    await mac.sync.cycle();
    await phone.sync.cycle();
    expect(phone.r.links.get(one!)!.deleted).toBe(true);
    expect(addLink(phone.r, 'b', 'a', 'relates')).toBe(one);
    for (const d of [phone, mac]) await d.sync.cycle();
    expect(mac.r.links.get(one!)).toMatchObject({ from_id: 'a', to_id: 'b', deleted: false });
  });
});
