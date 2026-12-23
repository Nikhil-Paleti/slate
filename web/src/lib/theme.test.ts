// @vitest-environment happy-dom
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it } from 'vitest';
import { keepTheme, lastTheme, showTheme } from './theme';

afterEach(() => {
  localStorage.clear();
  delete document.documentElement.dataset.micaAccent;
});

describe('the theme on the page', () => {
  it('is blue in a browser that has kept no other', () => {
    expect(lastTheme()).toBe('blue');
    localStorage.setItem('slate.themeColor', 'beige');
    expect(lastTheme()).toBe('blue');
  });

  it('is named on the page, and kept for the next start only when told to', () => {
    showTheme('green');
    expect(document.documentElement.dataset.micaAccent).toBe('green');
    expect(lastTheme()).toBe('blue');
    keepTheme('green');
    expect(lastTheme()).toBe('green');
  });

  it("loads mica's colors after its tokens, and shows the kept one before the app is drawn", () => {
    const file = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
    expect(file('../styles/theme.css')).toContain("@import 'mica/tokens.css';\n@import 'mica/accents.css';");
    const main = file('../main.ts');
    expect(main.indexOf('showTheme(lastTheme())')).toBeGreaterThan(-1);
    expect(main.indexOf('showTheme(lastTheme())')).toBeLessThan(main.indexOf('mount(App'));
  });
});
