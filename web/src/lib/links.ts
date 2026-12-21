// Links between tasks (notes too): one blocks another, two relate, or one
// led to another. A link's id comes from its two tasks and its kind, worked
// out the same way as the server (src/links.rs), so the same link made on
// two devices is one row.

import type { Replica } from './replica.svelte';
import type { Link, LinkKind, Task } from './types';

/** `<kind>_` and two FNV-1a passes over the seed's UTF-8 bytes, in hex. */
export function stableId(kind: string, seed: string): string {
  const bytes = new TextEncoder().encode(seed);
  const fnv = (basis: bigint) => {
    let h = basis;
    for (const b of bytes) h = ((h ^ BigInt(b)) * 0x100000001b3n) & 0xffffffffffffffffn;
    return h.toString(16).padStart(16, '0');
  };
  return `${kind}_${fnv(0xcbf29ce484222325n)}${fnv(0x6c62272e07bb0142n)}`;
}

/** A link's id; `relates` has no direction, so its tasks go in sorted order. */
export function linkId(from: string, to: string, kind: LinkKind): string {
  const [a, b] = kind === 'relates' && to < from ? [to, from] : [from, to];
  return stableId('link', `${a}|${b}|${kind}`);
}

/** What a link means seen from one of its tasks. */
export type Role = 'blocks' | 'blocked_by' | 'relates' | 'source_of' | 'came_from';

export const ROLES: readonly Role[] = ['blocks', 'blocked_by', 'relates', 'source_of', 'came_from'];

export const ROLE_NAMES: Record<Role, string> = {
  blocks: 'Blocks',
  blocked_by: 'Blocked by',
  relates: 'Relates to',
  source_of: 'Led to',
  came_from: 'Came from',
};

export function roleOf(link: Link, taskId: string): Role {
  const out = link.from_id === taskId;
  if (link.kind === 'blocks') return out ? 'blocks' : 'blocked_by';
  if (link.kind === 'source') return out ? 'source_of' : 'came_from';
  return 'relates';
}

/** The link a role makes from this task to another: (from, to, kind). */
export function ends(taskId: string, otherId: string, role: Role): [string, string, LinkKind] {
  switch (role) {
    case 'blocks':
      return [taskId, otherId, 'blocks'];
    case 'blocked_by':
      return [otherId, taskId, 'blocks'];
    case 'source_of':
      return [taskId, otherId, 'source'];
    case 'came_from':
      return [otherId, taskId, 'source'];
    default:
      // Either way round is the same link; its ends go in the order its id
      // uses, so two devices write the same values.
      return taskId < otherId ? [taskId, otherId, 'relates'] : [otherId, taskId, 'relates'];
  }
}

export interface TaskLink {
  link: Link;
  role: Role;
  other: Task;
}

/** A task's links, in role order then oldest first, leaving out deleted tasks. */
export function linksOf(links: Iterable<Link>, tasks: ReadonlyMap<string, Task>, taskId: string): TaskLink[] {
  const out: TaskLink[] = [];
  for (const link of links) {
    if (link.deleted || !link.from_id || !link.to_id || link.from_id === link.to_id) continue;
    if (link.from_id !== taskId && link.to_id !== taskId) continue;
    const other = tasks.get(link.from_id === taskId ? link.to_id : link.from_id);
    if (!other || other.deleted) continue;
    out.push({ link, role: roleOf(link, taskId), other });
  }
  return out.sort(
    (a, b) => ROLES.indexOf(a.role) - ROLES.indexOf(b.role) || a.link.created - b.link.created || (a.link.id < b.link.id ? -1 : 1),
  );
}

/** Links two tasks, or brings back the same link if it was removed. Returns its id, or null for a task and itself. */
export function addLink(r: Replica, taskId: string, otherId: string, role: Role): string | null {
  if (taskId === otherId) return null;
  const [from, to, kind] = ends(taskId, otherId, role);
  const live = [...r.links.values()].find(
    (l) =>
      !l.deleted &&
      l.kind === kind &&
      ((l.from_id === from && l.to_id === to) || (kind === 'relates' && l.from_id === to && l.to_id === from)),
  );
  if (live) return live.id;
  const id = linkId(from, to, kind);
  // A removed link comes back with the tasks it had: they're set once.
  if (r.links.get(id)?.from_id) r.edit('link', id, { deleted: false });
  else r.edit('link', id, { from_id: from, to_id: to, kind, deleted: false });
  return id;
}

export function removeLink(r: Replica, link: Link): void {
  r.edit('link', link.id, { deleted: true });
}

export function restoreLink(r: Replica, link: Link): void {
  r.edit('link', link.id, { deleted: false });
}
