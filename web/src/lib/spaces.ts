// Spaces he makes himself: the switcher's list, and (in later steps) making,
// renaming and deleting them.

import type { SwitcherItem, SwitcherSeparator } from 'mica';
import type { Space } from './types';
import type { SpaceChoice } from './view';

/** The switcher's rows: each space with its key, then All spaces below a line. */
export function spaceItems(spaces: readonly Space[]): (SwitcherItem<SpaceChoice> | SwitcherSeparator)[] {
  if (!spaces.length) return [];
  return [
    ...spaces.map((s) => ({ value: s.id, label: s.name, hint: s.key })),
    { separator: true as const },
    { value: 'all', label: 'All spaces', icon: 'list' as const },
  ];
}
