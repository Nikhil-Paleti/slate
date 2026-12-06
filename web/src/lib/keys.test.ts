import { describe, expect, it } from 'vitest';
import { moveSelection } from './keys';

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
