import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const here = (p: string) => new URL(p, import.meta.url);

describe('cascade layers', () => {
  it('names reset before mica', () => {
    expect(readFileSync(here('./layers.css'), 'utf8')).toMatch(/@layer reset, mica;/);
  });

  it('loads layers.css before any other CSS', () => {
    const main = readFileSync(here('../main.ts'), 'utf8');
    const css = [...main.matchAll(/import '([^']+\.css)'/g)].map((m) => m[1]);
    expect(css[0]).toBe('./styles/layers.css');
  });
});
