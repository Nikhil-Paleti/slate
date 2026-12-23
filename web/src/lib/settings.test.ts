import { describe, expect, it } from 'vitest';
import { Replica } from './replica.svelte';
import { MemoryStore } from './persist';
import { spaceViewOf, expandSubtasksOf, isClock, openInOf, setArchiveAfter, setSpaceView, setEveningAt, setExpandSubtasks, setOpenIn, setThemeColor, setTopicView, setWeekStart, settingsOf, themeColorOf, topicViewOf, weekStartOf, wholeNumber } from './settings';

function replica(): Replica {
  return new Replica(new MemoryStore(), 'mac');
}

describe('settings', () => {
  it('start empty, with no defaults', () => {
    expect(settingsOf(replica()).evening_at).toBeNull();
  });

  it('keep the evening time in the one settings row and queue it', () => {
    const r = replica();
    expect(setEveningAt(r, '21:30')).toBe(true);
    expect(settingsOf(r).evening_at).toBe('21:30');
    expect(r.outbox.map((o) => [o.entity, o.id, o.field, o.value])).toEqual([['setting', 'me', 'evening_at', '21:30']]);
    expect(setEveningAt(r, null)).toBe(true);
    expect(settingsOf(r).evening_at).toBeNull();
  });

  it('turn away times the server would', () => {
    const r = replica();
    for (const bad of ['24:00', '9:30', '09:60', '0930', '']) expect(setEveningAt(r, bad)).toBe(false);
    expect(r.outbox).toHaveLength(0);
    expect(isClock('00:00')).toBe(true);
    expect(isClock('23:59')).toBe(true);
  });

  it('send nothing when the time is unchanged', () => {
    const r = replica();
    setEveningAt(r, '20:00');
    setEveningAt(r, '20:00');
    expect(r.outbox).toHaveLength(1);
  });

  it('start weeks on Monday until he picks a day, then keep his day', () => {
    const r = replica();
    expect(settingsOf(r).week_start).toBeNull();
    expect(weekStartOf(r)).toBe(1);
    expect(setWeekStart(r, 0)).toBe(true);
    expect(weekStartOf(r)).toBe(0);
    expect(r.outbox.map((o) => [o.entity, o.id, o.field, o.value])).toEqual([['setting', 'me', 'week_start', 0]]);
    expect(setWeekStart(r, 0)).toBe(true);
    expect(r.outbox).toHaveLength(1);
    expect(setWeekStart(r, null)).toBe(true);
    expect(weekStartOf(r)).toBe(1);
  });

  it('turn away a week start the server would', () => {
    const r = replica();
    for (const bad of [7, -1, 1.5]) expect(setWeekStart(r, bad)).toBe(false);
    expect(r.outbox).toHaveLength(0);
  });

  it('open tasks as a full page until he picks the side bar, then keep his pick', () => {
    const r = replica();
    expect(settingsOf(r).open_in).toBeNull();
    expect(openInOf(r)).toBe('page');
    setOpenIn(r, 'side');
    expect(openInOf(r)).toBe('side');
    setOpenIn(r, 'side');
    expect(r.outbox.map((o) => [o.entity, o.id, o.field, o.value])).toEqual([['setting', 'me', 'open_in', 'side']]);
    setOpenIn(r, 'page');
    expect(openInOf(r)).toBe('page');
  });

  it('open topics and spaces on the canvas until he picks a view', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    expect([topicViewOf(r), spaceViewOf(r)]).toEqual(['canvas', 'canvas']);
    setTopicView(r, 'list');
    setSpaceView(r, 'tasks');
    setSpaceView(r, 'tasks');
    expect([topicViewOf(r), spaceViewOf(r)]).toEqual(['list', 'tasks']);
    expect(r.outbox.map((o) => [o.field, o.value])).toEqual([['topic_view', 'list'], ['space_view', 'tasks']]);
  });

  it('keep the auto-archive delay empty until he sets one, within what the server takes', () => {
    const r = replica();
    expect(settingsOf(r).archive_after_days).toBeNull();
    expect(setArchiveAfter(r, 90)).toBe(true);
    expect(r.outbox.map((o) => [o.field, o.value])).toEqual([['archive_after_days', 90]]);
    for (const bad of [0, -3, 1.5, 3654]) expect(setArchiveAfter(r, bad)).toBe(false);
    expect(setArchiveAfter(r, null)).toBe(true);
    expect(settingsOf(r).archive_after_days).toBeNull();
    expect(wholeNumber(' 30 ', 3653)).toBe(30);
    expect(wholeNumber('', 3653)).toBeNull();
    for (const bad of ['0', 'abc', '2.5', '9999']) expect(wholeNumber(bad, 3653)).toBeUndefined();
  });

  it('keep subtasks folded until he turns that off', () => {
    const r = replica();
    expect(expandSubtasksOf(r)).toBe(false);
    setExpandSubtasks(r, false);
    expect(r.outbox).toHaveLength(0);
    setExpandSubtasks(r, true);
    expect(expandSubtasksOf(r)).toBe(true);
    expect(r.outbox.map((o) => [o.field, o.value])).toEqual([['expand_subtasks', true]]);
  });

  it('keep the app blue until he picks a color it has, then that one', () => {
    const r = replica();
    expect(settingsOf(r).theme_color).toBeNull();
    expect(themeColorOf(r)).toBe('blue');
    setThemeColor(r, 'cyan');
    setThemeColor(r, 'cyan');
    expect(themeColorOf(r)).toBe('cyan');
    expect(r.outbox.map((o) => [o.entity, o.id, o.field, o.value])).toEqual([['setting', 'me', 'theme_color', 'cyan']]);
    // One from a newer slate, which this one can't show.
    r.edit('setting', 'me', { theme_color: 'puce' });
    expect(themeColorOf(r)).toBe('blue');
  });
});
