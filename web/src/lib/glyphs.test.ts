import { iconPath } from 'mica';
import { describe, expect, it } from 'vitest';
import './glyphs';

describe("slate's glyphs", () => {
  it('adds the agent sparkle to mica’s icon set', () => {
    expect(iconPath('sparkle')).toMatch(/^M/);
  });
});
