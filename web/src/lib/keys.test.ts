import { describe, expect, it } from 'vitest';
import { Chord, moveSelection } from './keys';

describe('moveSelection', () => {
  const order = ['a', 'b', 'c'];
  it('starts at the top going down and at the bottom going up', () => {
    expect(moveSelection(order, null, 1)).toBe('a');
    expect(moveSelection(order, null, -1)).toBe('c');
    expect(moveSelection(order, 'gone', 1)).toBe('a');
  });
  it('moves and stops at the ends', () => {
    expect(moveSelection(order, 'a', 1)).toBe('b');
    expect(moveSelection(order, 'c', 1)).toBe('c');
    expect(moveSelection(order, 'a', -1)).toBe('a');
    expect(moveSelection([], 'a', 1)).toBeNull();
  });
});

describe('Chord', () => {
  it('finishes N then P or H when the second key comes soon', () => {
    const chord = new Chord('n', ['p', 'h']);
    expect(chord.press('n', 0)).toBe('start');
    expect(chord.press('p', 500)).toBe('p');
    expect(chord.press('p', 600)).toBeNull();
    expect(chord.press('n', 1000)).toBe('start');
    expect(chord.press('x', 1100)).toBeNull();
    expect(chord.press('h', 1200)).toBeNull();
    expect(chord.press('n', 2000)).toBe('start');
    expect(chord.press('h', 4000)).toBeNull();
  });
});
