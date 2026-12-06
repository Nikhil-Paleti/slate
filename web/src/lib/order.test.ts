import { describe, expect, it } from 'vitest';
import { between, placeAt, spread } from './order';

describe('between', () => {
  it('makes a key in the gap', () => {
    for (const [a, b] of [
      ['', null],
      ['', 'i'],
      ['i', null],
      ['a', 'b'],
      ['a', 'a1'],
      ['az', 'b'],
      ['a1', 'a2'],
    ] as [string, string | null][]) {
      const k = between(a, b)!;
      expect(k > a, `${k} > ${a}`).toBe(true);
      if (b) expect(k < b, `${k} < ${b}`).toBe(true);
      expect(k.endsWith('0')).toBe(false);
    }
  });

  it('keeps finding room when inserting over and over', () => {
    let lo = '';
    let hi: string | null = null;
    for (let n = 0; n < 200; n++) {
      const k: string = between(lo, hi)!;
      expect(k).not.toBeNull();
      if (n % 2) lo = k;
      else hi = k;
    }
  });

  it('says when there is no room', () => {
    expect(between('b', 'a')).toBeNull();
    expect(between('a', 'a')).toBeNull();
    expect(between('A', 'B')).toBeNull();
  });
});

describe('placeAt', () => {
  it('moves one card when there is room', () => {
    const col = [
      { id: 'a', position: 'a' },
      { id: 'b', position: 'c' },
    ];
    const out = placeAt([...col, { id: 'x', position: 'z' }], 'x', 1);
    expect([...out.keys()]).toEqual(['x']);
    const k = out.get('x')!;
    expect(k > 'a' && k < 'c').toBe(true);
  });

  it('renumbers a column that has no order yet', () => {
    const col = ['a', 'b', 'c'].map((id) => ({ id, position: '' }));
    const out = placeAt(col, 'c', 1);
    const pos = (id: string) => out.get(id) ?? '';
    expect(pos('a') < pos('c') && pos('c') < pos('b')).toBe(true);
  });

  it('spreads keys in order', () => {
    const keys = spread(50);
    expect([...keys].sort()).toEqual(keys);
    expect(new Set(keys).size).toBe(50);
  });
});
