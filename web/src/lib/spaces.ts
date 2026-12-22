// Spaces he makes himself: the switcher's list, and making and renaming
// them. A space's key is the prefix of its task ids (GDN-12).

import type { SwitcherAction, SwitcherItem, SwitcherSeparator } from 'mica';
import { between } from './order';
import type { Replica } from './replica.svelte';
import type { Space } from './types';
import type { Ui } from './ui.svelte';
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

/** The commands under the spaces in the switcher. */
export function spaceMenuActions(ui: Ui): SwitcherAction[] {
  return [
    { label: 'New space', icon: 'plus', onselect: () => (ui.newSpace = true) },
    { label: 'Manage spaces', icon: 'settings', onselect: () => (ui.settings = 'spaces') },
  ];
}

/** The server's rule for a key: 1 to 5 capital letters or digits, starting with a letter. */
export const KEY_RULE = /^[A-Z][A-Z0-9]{0,4}$/;

/** A key's help line, said the same in every dialog. */
export const KEY_HELP = 'Up to 5 capital letters or digits, starting with a letter. Used in task ids like GDN-12.';

/**
 * A key to start from, made from the name as it's typed: the first
 * letters of each word for two words or more ("Side projects" is SP),
 * else the first three letters ("Garden" is GAR). A number goes on the
 * end when another space has it.
 */
export function suggestKey(name: string, spaces: readonly Space[], selfId: string | null = null): string {
  const words = name
    .toUpperCase()
    .split(/[^A-Z0-9]+/)
    .filter(Boolean);
  const first = words.findIndex((w) => /^[A-Z]/.test(w));
  if (first < 0) return '';
  const rest = words.slice(first);
  let key = rest.length > 1 ? rest.map((w) => w[0]).join('').slice(0, 4) : rest[0]!.slice(0, 3);
  if (!taken(key, spaces, selfId)) return key;
  for (let n = 2; n < 10; n++) {
    const k = key.slice(0, 4) + n;
    if (!taken(k, spaces, selfId)) return k;
  }
  return key;
}

function taken(key: string, spaces: readonly Space[], selfId: string | null): Space | undefined {
  return spaces.find((s) => !s.deleted && s.id !== selfId && s.key.toUpperCase() === key.toUpperCase());
}

/** What's wrong with a key, or '' when it's fine. */
export function keyProblem(key: string, spaces: readonly Space[], selfId: string | null = null): string {
  if (!key) return 'Give the space a key.';
  if (!KEY_RULE.test(key)) return 'Use up to 5 capital letters or digits, starting with a letter.';
  const other = taken(key, spaces, selfId);
  return other ? `${other.name} uses ${other.key} already.` : '';
}

/** A new space at the end of the list. Returns its id, or null if the name or key won't do. */
export function createSpace(r: Replica, name: string, key: string, spaces: readonly Space[]): string | null {
  const n = name.trim();
  if (!n || keyProblem(key, spaces)) return null;
  const last = spaces.filter((s) => !s.deleted).at(-1)?.position ?? '';
  return r.create('space', { name: n, key, position: between(last, null) ?? '' });
}

/** Renames a space, and changes its key when one is given. False if the name or key won't do. */
export function renameSpace(r: Replica, space: Space, name: string, key: string, spaces: readonly Space[]): boolean {
  const n = name.trim();
  if (!n || keyProblem(key, spaces, space.id)) return false;
  const fields: Partial<Space> = {};
  if (n !== space.name) fields.name = n;
  if (key !== space.key) fields.key = key;
  if (Object.keys(fields).length) r.edit('space', space.id, fields);
  return true;
}

/** How many tasks the space holds, done ones included. */
export function taskCount(r: Replica, spaceId: string): number {
  let n = 0;
  for (const t of r.tasks.values()) if (t.space_id === spaceId && !t.deleted) n++;
  return n;
}

/**
 * Deletes a space with its tasks, projects, habits and labels. Returns an
 * undo that brings back just those, not things deleted before.
 */
export function deleteSpace(r: Replica, space: Space): () => void {
  const gone: [Kind, string][] = [];
  const sweep = (kind: Kind, items: Iterable<{ id: string; space_id: string | null; deleted: boolean }>) => {
    for (const x of items) if (x.space_id === space.id && !x.deleted) gone.push([kind, x.id]);
  };
  sweep('task', r.tasks.values());
  sweep('project', r.projects.values());
  sweep('habit', r.habits.values());
  sweep('label', r.labels.values());
  for (const [kind, id] of gone) r.edit(kind, id, { deleted: true });
  r.edit('space', space.id, { deleted: true });
  return () => {
    r.edit('space', space.id, { deleted: false });
    for (const [kind, id] of gone) r.edit(kind, id, { deleted: false });
  };
}

type Kind = 'task' | 'project' | 'habit' | 'label';
