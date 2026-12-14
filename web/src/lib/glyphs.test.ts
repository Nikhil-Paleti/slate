import { iconPath } from 'mica';
import { describe, expect, it } from 'vitest';
import './glyphs';

describe("slate's glyphs", () => {
  it('adds the agent sparkle to mica’s icon set', () => {
    expect(iconPath('sparkle')).toMatch(/^M/);
  });

  it('adds mica’s extra icons, which habits and interests use', () => {
    for (const name of ['book', 'dumbbell', 'compass', 'paddle']) expect(iconPath(name)).toBeTruthy();
  });
});
