import { describe, expect, it } from 'vitest';
import { addNote, editNote, linkOf, notesOf, openCount, pinNote, removeNote, restoreNote, toggleNote } from './notes';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { hlc } from './test/fake-server';
import type { LoggedChange } from './types';

const house = { project_id: 'house' };
const blender = { interest_id: 'blender' };
const list = (r: Replica, owner: Parameters<typeof notesOf>[1] = house) => notesOf(r.notes.values(), owner);
const texts = (r: Replica, owner: Parameters<typeof notesOf>[1] = house) => list(r, owner).map((n) => n.text);

describe('notes', () => {
  it('adds notes at the end of their own project or interest', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    addNote(r, house, ' Floor plan ', '', list(r));
    addNote(r, house, 'Paint', 'example.com/paint', list(r));
    addNote(r, blender, 'Donut tutorial', '', list(r, blender));
    expect(addNote(r, house, '  ', '', list(r))).toBeNull();
    expect(addNote(r, house, 'Bad link', 'not a link', list(r))).toBeNull();
    expect(texts(r)).toEqual(['Floor plan', 'Paint']);
    expect(texts(r, blender)).toEqual(['Donut tutorial']);
    expect(list(r)[1]).toMatchObject({ project_id: 'house', interest_id: null, url: 'https://example.com/paint', done: false, pinned: false });
    // Only the owner's field is sent, so the server's one-parent rule holds.
    const fields = r.outbox.filter((c) => c.id === list(r, blender)[0]!.id).map((c) => c.field);
    expect(fields).toContain('interest_id');
    expect(fields).not.toContain('project_id');
  });

  it('pins to the top, ticks, edits, removes and restores', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    for (const t of ['Floor plan', 'Paint', 'Tiles']) addNote(r, house, t, '', list(r));
    const [plan, paint, tiles] = list(r);
    pinNote(r, tiles!, true);
    expect(texts(r)).toEqual(['Tiles', 'Floor plan', 'Paint']);
    toggleNote(r, plan!);
    expect(openCount(list(r))).toBe(2);
    expect(editNote(r, r.notes.get(paint!.id)!, 'Paint, matte', 'https://example.com/matte')).toBe(true);
    expect(editNote(r, r.notes.get(paint!.id)!, '', 'nope nope')).toBe(false);
    expect(r.notes.get(paint!.id)).toMatchObject({ text: 'Paint, matte', url: 'https://example.com/matte' });
    removeNote(r, r.notes.get(tiles!.id)!);
    expect(texts(r)).toEqual(['Floor plan', 'Paint, matte']);
    restoreNote(r, r.notes.get(tiles!.id)!);
    expect(texts(r)).toEqual(['Tiles', 'Floor plan', 'Paint, matte']);
  });

  it('reads links the way the server checks them', () => {
    expect(linkOf('')).toBe('');
    expect(linkOf(' https://example.com/a ')).toBe('https://example.com/a');
    expect(linkOf('HTTP://example.com')).toBe('HTTP://example.com');
    expect(linkOf('example.com')).toBe('https://example.com');
    expect(linkOf('https://')).toBeNull();
    expect(linkOf('https:///path')).toBeNull();
    expect(linkOf('https://example.com/<script>')).toBeNull();
    expect(linkOf(`https://example.com/${'a'.repeat(2000)}`)).toBeNull();
  });

  it('takes notes made on another device', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const pulled = (id: string, field: string, value: unknown, ms: number) =>
      ({ entity: 'note', id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil' }) as LoggedChange;
    r.applyRemote(pulled('n1', 'interest_id', 'blender', 1000), true);
    r.applyRemote(pulled('n1', 'text', 'Donut tutorial', 1001), true);
    r.applyRemote(pulled('n1', 'pinned', true, 1002), true);
    expect(list(r, blender)).toMatchObject([{ id: 'n1', text: 'Donut tutorial', pinned: true, done: false }]);
    expect(r.agentEdits.size).toBe(0);
  });
});
