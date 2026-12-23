import { describe, expect, it } from 'vitest';
import { againstEstimate, asked, busiestText, compared, hourText, rowText, type HourRow } from './look-back';
import { formatLength } from './time';

const none: [string, string] = ['', ''];
/** A Wednesday. */
const TODAY = '2026-05-13';

describe('the periods', () => {
  it('compares each with the same stretch before it', () => {
    expect(asked('days_7', TODAY, 1, none)).toEqual({ from: '2026-05-07', to: TODAY, before: '2026-04-30', than: 'the 7 days before' });
    expect(asked('week', TODAY, 1, none)).toEqual({ from: '2026-05-11', to: TODAY, before: '2026-05-04', than: 'the same days last week' });
    expect(asked('last_week', TODAY, 1, none)).toEqual({ from: '2026-05-04', to: '2026-05-10', before: '2026-04-27', than: 'the week before' });
    expect(asked('month', TODAY, 1, none)).toEqual({ from: '2026-05-01', to: TODAY, before: '2026-04-01', than: 'the same days in April' });
    expect(asked('year', TODAY, 1, none)).toEqual({ from: '2026-01-01', to: TODAY, before: '2025-01-01', than: 'the same days in 2025' });
    expect(asked('own', TODAY, 1, ['2026-05-02', '2026-05-02'])).toMatchObject({ before: '2026-05-01', than: 'the day before' });
  });

  it('starts weeks on the day he picked, and January looks at December', () => {
    expect(asked('week', TODAY, 0, none).from).toBe('2026-05-10');
    expect(asked('week', TODAY, 3, none)).toMatchObject({ from: TODAY, to: TODAY });
    expect(asked('month', '2026-01-09', 1, none)).toMatchObject({ before: '2025-12-01', than: 'the same days in December' });
  });
});

describe('the words', () => {
  it('compares two numbers', () => {
    expect(compared(7, 3, 'last week')).toBe('4 more than last week');
    expect(compared(3, 3, 'last week')).toBe('Same as last week');
    expect(compared(0, 0, 'last week')).toBeUndefined();
    expect(compared(60_000, 3_660_000, 'last week', formatLength)).toBe('1h 00m less than last week');
    expect(compared(60_500, 60_000, 'last week', formatLength)).toBe('Same as last week');
  });

  it('sets time against an estimate', () => {
    expect(againstEstimate(60, 90 * 60_000)).toBe('50% over');
    expect(againstEstimate(60, 45 * 60_000)).toBe('25% under');
    expect(againstEstimate(60, 60 * 60_000)).toBe('On target');
  });

  it('says when he is busiest', () => {
    const row = (r: Partial<HourRow>) => r as HourRow;
    const days = [row({ day: '2026-05-12' }), row({ day: TODAY })];
    const busy = { changes: 42, row: 1, from: 21, to: 0, share: 45 };
    expect(busiestText(busy, days, 'you')).toBe(
      'You were busiest on Wednesday, and between 9 PM and 12 AM: 45% of 42 changes fell in those three hours.',
    );
    expect(busiestText({ ...busy, row: null }, days, 'agents')).toMatch(/^Your agents were busiest between 9 PM/);
    expect(busiestText({ ...busy, row: 0 }, [row({ weekday: 3 })], 'you')).toContain('on Wednesdays,');
    expect(busiestText(null, days, 'you')).toMatch(/^Too few/);
    expect([rowText(days[1]!), rowText(row({ day: '2026-05-10' })), rowText(row({ weekday: 0 }))]).toEqual(['Wed 13', 'Sun 10', 'Sun']);
    expect([0, 4, 12, 23].map(hourText)).toEqual(['12 AM', '4 AM', '12 PM', '11 PM']);
  });
});
