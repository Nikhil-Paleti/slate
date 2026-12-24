import { describe, expect, it } from 'vitest';
import { setDoOn, setDoUntil } from './actions';
import { MemoryStore } from './persist';
import { isRepeating, missedText, nextTurn, ruleOn, setRepeats, skipTurn, turnText, type Repeats } from './repeat';
import { Replica } from './replica.svelte';

const TODAY = '2026-12-24'; // Thursday
const TUESDAYS: Repeats = { every: 'week', days: [2] };

function setup(do_on: string | null, rule?: Repeats) {
  const r = new Replica(new MemoryStore(), 'dev1');
  const id = r.create('task', { title: 'Trash', status: 'todo', estimate: 10, do_on });
  const t = () => r.tasks.get(id)!;
  if (rule) setRepeats(r, t(), rule, TODAY);
  return { r, t, days: () => [t().do_on, t().repeat_day, nextTurn(t())] };
}

describe('repeating tasks', () => {
  it('start on their own day, or the first date after it', () => {
    expect(setup('2026-12-22', TUESDAYS).days()).toEqual(['2026-12-22', '2026-12-22', '2026-12-29']);
    expect(setup('2027-01-01', TUESDAYS).days()).toEqual(['2027-01-05', '2027-01-05', '2027-01-12']);
    expect(setup('2026-11-01', TUESDAYS).days()).toEqual(['2026-12-29', '2026-12-29', '2027-01-05']);
    expect(setup(null, ruleOn('month', TODAY)).days()).toEqual([TODAY, TODAY, '2027-01-24']);
  });

  it('keep their dates when a turn is moved, and count from its last day', () => {
    const { r, t, days } = setup('2027-01-01', ruleOn('month', '2027-01-01'));
    setDoOn(r, t(), '2026-12-30');
    expect(days()).toEqual(['2026-12-30', '2027-01-01', '2027-02-01']);
    setDoOn(r, t(), '2027-01-04');
    expect(days()).toEqual(['2027-01-04', '2027-01-01', '2027-02-01']);
    setDoUntil(r, t(), '2027-02-02');
    expect(nextTurn(t())).toBe('2027-03-01');
  });

  it('stop, and say nothing of a turn then', () => {
    const { r, t, days } = setup('2026-12-22', TUESDAYS);
    expect(isRepeating(t())).toBe(true);
    r.edit('task', t().id, { missed_on: '2026-12-15' });
    expect(missedText(t())).toBe('Missed Dec 15');
    setRepeats(r, t(), null, TODAY);
    expect(days()).toEqual(['2026-12-22', null, null]);
    expect([isRepeating(t()), missedText(t())]).toEqual([false, null]);
  });

  it('skip to the next date with the checklist unticked, and back', () => {
    const { r, t, days } = setup('2026-12-22', TUESDAYS);
    const item = r.create('checkitem', { task_id: t().id, text: 'Kitchen', done: true, position: 'a' });
    r.edit('task', t().id, { status: 'in_progress', missed_on: '2026-12-15' });
    const undo = skipTurn(r, t())!;
    expect(days()).toEqual(['2026-12-29', '2026-12-29', '2027-01-05']);
    expect([t().status, t().missed_on, r.checkitems.get(item)!.done]).toEqual(['todo', null, false]);
    undo();
    expect(days()).toEqual(['2026-12-22', '2026-12-22', '2026-12-29']);
    expect([t().status, t().missed_on, r.checkitems.get(item)!.done]).toEqual(['in_progress', '2026-12-15', true]);
    setRepeats(r, t(), null, TODAY);
    expect(skipTurn(r, t())).toBeNull();
  });

  it('name the day of the next one', () => {
    expect(turnText('2026-12-29', TODAY)).toBe('Tue, Dec 29');
    expect(turnText('2027-01-05', TODAY)).toBe('Tue, Jan 5');
    expect(turnText('2027-12-24', TODAY)).toBe('Fri, Dec 24, 2027');
  });
});
