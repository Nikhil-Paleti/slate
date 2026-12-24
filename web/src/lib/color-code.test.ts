import { describe, expect, it } from 'vitest';
import { colorsOf, loadColors } from './color-code';

const parts = (info: string, code: string) => colorsOf(info, code)!.map((c) => `${c.kind} ${code.slice(c.from, c.to)}`);

describe('the colors of code', () => {
  it('wait for what colors it, and other text has none', async () => {
    expect(colorsOf('python', 'x = 1')).toBeNull();
    expect(colorsOf('', 'x = 1')).toEqual([]);
    expect(colorsOf('math', 'x = 1')).toEqual([]);
    await loadColors();
    expect(colorsOf('zig', 'x = 1')).toEqual([]);
    expect(colorsOf('constructor', 'x = 1')).toEqual([]);
  });

  it('say what each part is, at its own place', () => {
    expect(parts('py', 'def f(a): return f"<{a + 1}> &" # it\'s')).toEqual(['keyword def', 'name f', 'keyword return', 'string f"<', 'number 1', 'string > &"', "comment # it's"]);
    expect(parts('cpp', 'auto s = this->b(nullptr); // hi')).toEqual(['keyword auto', 'keyword this', 'type b', 'number nullptr', 'comment // hi']);
    expect(parts('json', '{"a": [1, "b"]}')).toEqual(['name "a"', 'number 1', 'string "b"']);
    expect(parts('diff', '-a\n+b')).toEqual(['removed -a', 'string +b']);
  });

  it.each([
    ['cuda', 'void k(float* a) { return; }'],
    ['rust', 'fn main() { let x = 5; }'],
    ['sh', 'for f in *.py; do echo "$f"; done'],
    ['yaml', 'a: 1'],
    ['bzl', 'cc_library(name = "x")'],
    ['sql', 'SELECT * FROM t'],
    ['toml', 'a = 1'],
    ['svelte', '<p class="x">{a}</p>'],
  ])('are there for %s', (info, code) => expect(parts(info, code).length).toBeGreaterThan(0));
});
