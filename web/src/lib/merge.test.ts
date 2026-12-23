import { describe, expect, it } from 'vitest';
import { apply, diff, merge } from './merge';

const L = (s: string) => s.split('');

describe('diff', () => {
  it('finds the least that changed, and makes one list from the other', () => {
    expect(diff(L('abcd'), L('abcd'))).toEqual([]);
    expect(diff(L('abcd'), L('axcd'))).toEqual([{ from: 1, to: 2, lines: ['x'] }]);
    expect(diff(L('abcd'), L('acde'))).toEqual([{ from: 1, to: 2, lines: [] }, { from: 4, to: 4, lines: ['e'] }]);
    for (const [a, b] of [['', 'ab'], ['ab', ''], ['kitten', 'sitting'], ['aabbaa', 'abab']] as const) expect(apply(L(a), diff(L(a), L(b)))).toEqual(L(b));
  });

  it('does not take forever on two long texts with nothing in common', () => {
    const many = (x: string) => Array.from({ length: 30000 }, (_, i) => `${x}${i}`);
    expect(diff(many('a'), many('b'))).toHaveLength(1);
  });
});

describe('merge', () => {
  it('keeps changes to different lines, and to different words of one', () => {
    expect(merge('a\nb\nc', 'A\nb\nc', 'a\nb\nC')).toBe('A\nb\nC');
    expect(merge('a\nb', 'A\nb', 'a\nB')).toBe('A\nB');
    expect(merge('Buy red paint today', 'Buy blue paint today', 'Buy red paint tomorrow')).toBe('Buy blue paint tomorrow');
    expect(merge('a\nb', 'b', 'a\nb\nc')).toBe('b\nc');
    expect(merge('a', 'A', 'a\nb')).toBe('A\nb');
    expect(merge('a', 'b\na', 'A')).toBe('b\nA');
  });

  it('says whose words stand where both changed the same ones', () => {
    expect(merge('red', 'blue', 'green')).toBe('blue');
    expect(merge('red', 'blue', 'green', { keep: 'theirs' })).toBe('green');
    expect(merge('red', 'red', 'green')).toBe('green');
    expect(merge('red', 'blue', 'blue')).toBe('blue');
  });

  it('keeps new lines from both when told to', () => {
    expect(merge('a', 'a\n\nmine', 'a\n\ntheirs')).toBe('a\n\nmine');
    expect(merge('a', 'a\n\nmine', 'a\n\ntheirs', { both: true })).toBe('a\n\ntheirs\n\nmine');
    expect(merge('a', 'a\nsame', 'a\nsame', { both: true })).toBe('a\nsame');
  });
});
