// How two tasks (notes too) are connected: one blocks the other, or they're
// related. Two tasks have one connection, and blocking wins when they have a
// link of each, as when two devices that were apart each made one. A link's
// id comes from its two tasks and its kind, worked out the same way as the
// server (src/links.rs), so the same link made on two devices is one row.
// `source` ("led to") is a kind from before, and reads as related.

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

/** How a task is connected to another, seen from it. */
export type Role = 'relates' | 'blocked_by' | 'blocks';

export const ROLES: readonly Role[] = ['relates', 'blocked_by', 'blocks'];

export const ROLE_NAMES: Record<Role, string> = {
  relates: 'Related to',
  blocked_by: 'Blocked by',
  blocks: 'Blocks',
};

export function roleOf(link: Link, taskId: string): Role {
  if (link.kind !== 'blocks') return 'relates';
  return link.from_id === taskId ? 'blocks' : 'blocked_by';
}

/** The link a role makes from this task to another: (from, to, kind). */
export function ends(taskId: string, otherId: string, role: Role): [string, string, LinkKind] {
  switch (role) {
    case 'blocks':
      return [taskId, otherId, 'blocks'];
    case 'blocked_by':
      return [otherId, taskId, 'blocks'];
    default:
      // Either way round is the same link; its ends go in the order its id
      // uses, so two devices write the same values.
      return taskId < otherId ? [taskId, otherId, 'relates'] : [otherId, taskId, 'relates'];
  }
}

export interface TaskLink {
  other: Task;
  role: Role;
  /** Every live link between the two. */
  links: Link[];
}

/** What a task is connected to, each once, oldest first. Deleted tasks are left out. */
export function linksOf(links: Iterable<Link>, tasks: ReadonlyMap<string, Task>, taskId: string): TaskLink[] {
  const out = new Map<string, TaskLink>();
  const mine = [...links].filter((l) => isLive(l) && (l.from_id === taskId || l.to_id === taskId)).sort(oldestFirst);
  for (const link of mine) {
    const other = tasks.get((link.from_id === taskId ? link.to_id : link.from_id)!);
    if (!other || other.deleted) continue;
    const role = roleOf(link, taskId);
    const seen = out.get(other.id);
    if (!seen) out.set(other.id, { other, role, links: [link] });
    else {
      seen.links.push(link);
      if (seen.role === 'relates') seen.role = role;
    }
  }
  return [...out.values()];
}

export const isLive = (l: Link): boolean => !l.deleted && !!l.from_id && !!l.to_id && l.from_id !== l.to_id;

export const oldestFirst = (a: Link, b: Link): number => a.created - b.created || (a.id < b.id ? -1 : 1);

/** Every live link between two tasks. */
export function linksBetween(r: Pick<Replica, 'links'>, one: string, other: string): Link[] {
  return [...r.links.values()].filter(
    (l) => isLive(l) && ((l.from_id === one && l.to_id === other) || (l.from_id === other && l.to_id === one)),
  );
}

/** Connects two tasks this way, in place of how they were. Returns the link's id, or null for a task and itself. */
export function addLink(r: Replica, taskId: string, otherId: string, role: Role): string | null {
  if (taskId === otherId) return null;
  const now = linksBetween(r, taskId, otherId);
  const same = now.find((l) => roleOf(l, taskId) === role);
  for (const l of now) if (l !== same) r.edit('link', l.id, { deleted: true });
  if (same) return same.id;
  const [from, to, kind] = ends(taskId, otherId, role);
  const id = linkId(from, to, kind);
  // A removed link comes back with the tasks it had: they're set once.
  if (r.links.get(id)?.from_id) r.edit('link', id, { deleted: false });
  else r.edit('link', id, { from_id: from, to_id: to, kind, deleted: false });
  return id;
}

/** Takes a connection away, and returns an undo. */
export function removeLinks(r: Replica, links: readonly Link[]): () => void {
  for (const l of links) r.edit('link', l.id, { deleted: true });
  return () => links.forEach((l) => r.edit('link', l.id, { deleted: false }));
}
