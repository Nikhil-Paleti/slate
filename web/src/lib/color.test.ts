import { describe, expect, it } from 'vitest';
import { COLORS, OWN_COLOR_OPTIONS } from './color';

describe('the colors an area can have', () => {
  it('start with none, which follows the theme', () => {
    expect(OWN_COLOR_OPTIONS.map((o) => o.value)).toEqual(['', ...COLORS]);
    expect(OWN_COLOR_OPTIONS[0]!.label).toBe('Theme color');
  });
});
