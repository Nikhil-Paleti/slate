// Color in the app: everything is in one theme at a time. That's the one from
// Settings, or while a space or a topic with a color is open, that color, for
// the whole app. So no space, topic or habit has a color of its own in the menu
// or in a list. Labels and canvas frames keep the colors he gives them.

import type { Accent } from 'mica';
import { topicSpaces, type SpaceRows } from './space-items';
import type { Topic } from './types';

/** The theme's color, for what mica draws gray when it's given none. */
export const THEME = 'var(--mica-primary)';

/** Every color the server takes for a space, a habit or a frame: mica's label hues, gray last. */
export const COLORS: readonly string[] = ['blue', 'orange', 'teal', 'amber', 'purple', 'pink', 'green', 'red', 'gray'];

/** Those colors, as a Select offers them. */
export const COLOR_OPTIONS: { value: string; label: string }[] = COLORS.map((c) => ({
  value: c,
  label: c[0]!.toUpperCase() + c.slice(1),
}));

/** Each color saved for a space or a topic, and the theme of mica's nearest to it. Gray has none. */
const THEMES: readonly (readonly [color: string, theme: Accent])[] = [
  ['blue', 'blue'],
  ['purple', 'violet'],
  ['pink', 'magenta'],
  ['red', 'red'],
  ['orange', 'orange'],
  ['amber', 'yellow'],
  ['green', 'green'],
  ['teal', 'cyan'],
];

/** The theme a saved color puts the app in; undefined for none. */
export function themeOf(color: string): Accent | undefined {
  return THEMES.find(([c]) => c === color)?.[1];
}

/** The color to save for a theme. */
export function colorOf(theme: Accent): string {
  return THEMES.find(([, t]) => t === theme)![0];
}

/** The theme a topic puts the app in: its own color's, or its main space's. */
export function topicTheme(topic: Topic, r: SpaceRows): Accent | undefined {
  return themeOf(topic.color) ?? themeOf(topicSpaces(topic, r)[0]?.color ?? '');
}
