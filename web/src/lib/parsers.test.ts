// Holds the web app's parsers to the cases in core/fixtures/parsers.json,
// which the server's and the CLI's shared parsers (slate-core) also run.
// A case with a "web" entry is a known difference: the web app gives that
// answer instead, for the reason in its "why".
import { readFileSync } from 'node:fs';
import { parseDuration } from 'mica';
import { describe, expect, it } from 'vitest';
import { between } from './order';
import { labelColor, parseQuickAdd, readClock } from './quickadd';
import { dateFrom, nextDate, repeatText, type Repeats } from './repeat';

interface Case {
  text?: string;
  web?: Record<string, unknown> & { why: string };
  [k: string]: unknown;
}

const all = JSON.parse(readFileSync(new URL('../../../core/fixtures/parsers.json', import.meta.url), 'utf8')) as Record<
  string,
  Case[]
> & { today: string };
const [y, m, d] = all.today.split('-').map(Number);
const today = new Date(y!, m! - 1, d!);

/** What the web app should answer for `key`: the shared answer, or its known difference. */
const want = (c: Case, key: string): unknown => (c.web && key in c.web ? c.web[key] : c[key]);

const quick = (text: string) => parseQuickAdd(text, { labels: [], topics: [], today });

describe('shared parser cases', () => {
  it('reads lengths', () => {
    for (const c of all.durations!) {
      const got = parseDuration(c.text!, { dayMinutes: (c.day as number | undefined) ?? 0 });
      // The shared reader's errors are all "no length" here.
      expect(got, JSON.stringify(c)).toBe(want(c, 'minutes') ?? null);
    }
  });

  it('reads times of day', () => {
    for (const c of all.clocks!) expect(readClock(c.text!), JSON.stringify(c)).toBe(want(c, 'time'));
  });

  it('reads days', () => {
    for (const c of all.dates!) {
      // As in quick-add, after a title word; the whole text must be the day.
      const p = quick(`x ${c.text}`);
      const got = p.title === 'x' ? p.doOn : null;
      expect(got, JSON.stringify(c)).toBe(want(c, 'date'));
    }
  });

  it('reads several days', () => {
    for (const c of all.spans!) {
      const p = quick(`x ${c.text}`);
      const got = p.title === 'x' ? [p.doOn, p.doUntil] : [null, null];
      expect(got, JSON.stringify(c)).toEqual([want(c, 'from'), want(c, 'to')]);
    }
  });

  it('reads priorities', () => {
    for (const c of all.priorities!) expect(quick(`x !${c.text}`).priority, JSON.stringify(c)).toBe(want(c, 'priority'));
  });

  it('makes position keys', () => {
    for (const c of all.order!) expect(between(c.a as string, c.b as string | null), JSON.stringify(c)).toBe(want(c, 'key'));
  });

  it('colours labels', () => {
    for (const c of all.label_colors!) expect(labelColor(c.name as string), JSON.stringify(c)).toBe(want(c, 'color'));
  });

  it('finds the next date of a repeat', () => {
    for (const c of all.repeats!) {
      const [rule, after, next] = [c.rule as Repeats, c.after as string, c.next as string];
      expect(nextDate(rule, after), JSON.stringify(c)).toBe(next);
      expect(dateFrom(rule, next), JSON.stringify(c)).toBe(next);
      expect(repeatText(rule), JSON.stringify(c)).toBe(c.says);
    }
  });

  it('reads a repeat in a title', () => {
    for (const c of all.repeat_words!) {
      const p = quick(`x ${c.text}`);
      const says = c.rule ? [c.rule, c.from, `x ${(c.left as string) ?? ''}`.trimEnd()] : [null, null, `x ${c.text}`];
      expect([p.repeat, p.doOn, p.title], JSON.stringify(c)).toEqual(says);
    }
  });
});
