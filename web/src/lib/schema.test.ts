// The app's idea of each kind of row against the server's. The server
// writes what it syncs to test/schema.json (a Rust test fails until the
// file is current); these tests fail when blank() or ENTITIES drift from it.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { ENTITIES, blank, type Entity } from './types';

const SERVER = JSON.parse(readFileSync(new URL('./test/schema.json', import.meta.url), 'utf8')) as Record<
  string,
  Record<string, unknown>
>;

/** Fields every row has here but the server keeps as times or ids, not synced fields. */
const LOCAL = new Set(['id', 'created', 'updated']);
/** Worked out here from other fields, never synced: completed and closed times follow the status. */
const DERIVED: Partial<Record<Entity, string[]>> = { task: ['completed', 'closed'], project: ['closed'] };

describe('the app matches what the server syncs', () => {
  it('knows every kind of row', () => {
    expect([...ENTITIES].sort()).toEqual(Object.keys(SERVER).sort());
  });

  for (const entity of ENTITIES) {
    it(`a fresh ${entity} has the server's fields and defaults`, () => {
      const server = SERVER[entity] ?? {};
      const mine = blank(entity, 'x') as unknown as Record<string, unknown>;
      const fields = Object.keys(mine).filter((f) => !LOCAL.has(f) && !(DERIVED[entity] ?? []).includes(f));
      expect(fields.sort()).toEqual(Object.keys(server).sort());
      for (const f of fields) expect([f, mine[f]]).toEqual([f, server[f]]);
    });
  }
});
