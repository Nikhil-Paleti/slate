import { describe, expect, it } from 'vitest';
import { Clock, format, msOf, parse } from './hlc';

describe('hlc', () => {
  it('reads back what it writes', () => {
    const text = format({ ms: 1733450000000, counter: 7, node: 'web-abc' });
    expect(text).toBe('0001733450000000-00007-web-abc');
    expect(parse(text)).toEqual({ ms: 1733450000000, counter: 7, node: 'web-abc' });
    expect(msOf(text)).toBe(1733450000000);
    expect(parse('nonsense')).toBeNull();
  });

  it('ticks forward even when the wall clock stands still or goes back', () => {
    const c = new Clock('web-a');
    const a = c.tick(1000);
    const b = c.tick(1000);
    const d = c.tick(900);
    expect(a < b && b < d).toBe(true);
    expect(msOf(d)).toBe(1000);
  });

  it('moves past a clock seen from another device', () => {
    const c = new Clock('web-a');
    c.tick(1000);
    c.observe(format({ ms: 5000, counter: 3, node: 'mac' }), 1000);
    const next = c.tick(1000);
    expect(next > format({ ms: 5000, counter: 3, node: 'mac' })).toBe(true);
  });

  it('rolls the counter into the next millisecond', () => {
    const c = new Clock('web-a');
    c.ms = 1000;
    c.counter = 99_999;
    expect(c.tick(1000)).toBe(format({ ms: 1001, counter: 0, node: 'web-a' }));
  });
});
