import { accents } from 'mica';
import { describe, expect, it } from 'vitest';
import { COLORS, colorOf, themeOf } from './color';

describe('the theme of a saved color', () => {
  it('is one of mica’s for every color but gray', () => {
    expect(COLORS.filter((c) => !themeOf(c))).toEqual(['gray']);
    expect([themeOf(''), themeOf('puce')]).toEqual([undefined, undefined]);
  });

  it('goes back to the same color, for every theme mica has', () => {
    for (const theme of accents) expect(themeOf(colorOf(theme))).toBe(theme);
  });
});
