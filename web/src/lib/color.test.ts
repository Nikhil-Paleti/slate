import { accents } from 'mica';
import { describe, expect, it } from 'vitest';
import { COLORS, colorOf, themeOf, topicTheme } from './color';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

describe('the theme of a saved color', () => {
  it('is one of mica’s for every color but gray', () => {
    expect(COLORS.filter((c) => !themeOf(c))).toEqual(['gray']);
    expect([themeOf(''), themeOf('puce')]).toEqual([undefined, undefined]);
  });

  it('goes back to the same color, for every theme mica has', () => {
    for (const theme of accents) expect(themeOf(colorOf(theme))).toBe(theme);
  });

  it('is a topic’s own, or its main area’s until it has one', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.edit('interest', 'garden', { name: 'Garden', state: 'active', color: 'red' });
    r.edit('project', 'beds', { name: 'Beds', interest_id: 'garden' });
    const theme = () => topicTheme(r.projects.get('beds')!, r);
    expect(theme()).toBe('red');
    r.edit('project', 'beds', { color: 'teal' });
    expect(theme()).toBe('cyan');
    r.edit('project', 'beds', { color: '' });
    r.edit('interest', 'garden', { color: '' });
    expect(theme()).toBeUndefined();
  });
});
