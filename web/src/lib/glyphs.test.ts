import { iconPath } from 'mica';
import { describe, expect, it } from 'vitest';
import './glyphs';

describe("mica's extra icons", () => {
  it('adds mica’s extra icons, which habits and interests use', () => {
    for (const name of ['book', 'dumbbell', 'compass', 'paddle']) expect(iconPath(name)).toBeTruthy();
  });
});
