import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { encodeShortId, newShortId, readShortId } from './short-id';

const examples = JSON.parse(
  readFileSync(new URL('../../../core/testdata/short_ids.json', import.meta.url), 'utf8'),
) as { encode: { bytes: number[]; id: string }[]; read: { given: string; id: string | null }[] };

describe('short ids', () => {
  it('makes the ids the server makes from the same bytes', () => {
    for (const { bytes, id } of examples.encode) {
      expect(encodeShortId(new Uint8Array(bytes))).toBe(id);
      expect(readShortId(id)).toBe(id);
    }
  });

  it('reads an id however it is typed, as the server does', () => {
    for (const { given, id } of examples.read) expect([given, readShortId(given)]).toEqual([given, id]);
  });

  it('makes a new one each time', () => {
    const ids = new Set(Array.from({ length: 200 }, newShortId));
    expect(ids.size).toBe(200);
    for (const id of ids) expect(id).toMatch(/^[0-9a-hjkmnp-tv-z]{8}$/);
  });
});
