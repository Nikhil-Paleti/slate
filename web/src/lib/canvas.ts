// Canvases: a project's or an interest's tasks and notes laid out on a
// plane. A task sits on a canvas through a placement holding its rect,
// "x,y,w,h". Ids are worked out the same way as the server (src/engine.rs),
// so a canvas opened, or a card placed, on two devices offline is one row.

import { stableId } from './links';
import type { Replica } from './replica.svelte';
import type { Link, Placement, Task } from './types';

/** A card's size when nothing has sized it. */
export const CARD = { w: 232, h: 96 } as const;
/** The space left between cards. */
export const GAP = 24;

/** What a canvas belongs to. */
export interface Home {
  kind: 'project' | 'interest';
  id: string;
}

/** A box on a canvas. A height of 0 lets the card fit its content. */
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A task on a canvas, where it sits. */
export interface Card {
  task: Task;
  placement: Placement;
  rect: Rect;
}

export const canvasId = (homeId: string) => `canvas_${homeId}`;

/** A task's place on a canvas: the same id on every device. */
export const placementId = (canvas: string, task: string) => stableId('place', `${canvas}|${task}`);

/** Reads "x,y,w,h"; a width of 0 is a card's own width. */
export function parseRect(s: string | null): Rect | null {
  const parts = (s ?? '').split(',').map(Number);
  if (parts.length !== 4 || parts.some((n) => !Number.isInteger(n))) return null;
  const [x, y, w, h] = parts as [number, number, number, number];
  return { x, y, w: w || CARD.w, h };
}

export const rectText = (r: Rect) => `${Math.round(r.x)},${Math.round(r.y)},${Math.round(r.w)},${Math.round(r.h)}`;

/** The height a rect takes up, for finding room: a card's own when it fits its content. */
const tall = (r: Rect) => r.h || CARD.h;

/** Top to bottom in bands half a card high, then left to right. */
const readingOrder = (a: Rect, b: Rect) => Math.floor(a.y / (CARD.h / 2)) - Math.floor(b.y / (CARD.h / 2)) || a.x - b.x;

/** The live cards on a canvas, in reading order. */
export function cardsOn(r: Replica, canvas: string): Card[] {
  const out: Card[] = [];
  for (const p of r.placements.values()) {
    if (p.deleted || p.canvas_id !== canvas || !p.task_id) continue;
    const task = r.tasks.get(p.task_id);
    const rect = parseRect(p.rect);
    if (!task || task.deleted || !rect) continue;
    out.push({ task, placement: p, rect });
  }
  return out.sort((a, b) => readingOrder(a.rect, b.rect));
}

/**
 * Open tasks and notes homed here that aren't on the canvas yet, in their
 * own order. Subtasks ride inside their parent's card, so they're left out.
 */
export function unplacedFor(r: Replica, home: Home, on: ReadonlySet<string>): Task[] {
  const homed = (t: Task) =>
    home.kind === 'project' ? t.project_id === home.id : t.interest_id === home.id && !t.project_id;
  return [...r.tasks.values()]
    .filter(
      (t) =>
        !t.deleted &&
        !t.parent_id &&
        homed(t) &&
        !on.has(t.id) &&
        (t.kind === 'note' || (t.status !== 'done' && t.status !== 'canceled')),
    )
    .sort((a, b) => (a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created));
}

/** Whether a task's home is this project or interest. */
const homedIn = (home: Home) => (t: Task) =>
  home.kind === 'project' ? t.project_id === home.id : t.interest_id === home.id && !t.project_id;

const byPosition = (a: Task, b: Task) =>
  a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created;

/**
 * Every task and note homed here, done ones too, in their own order, each
 * subtask right after its parent; a subtask whose parent lives elsewhere
 * stands on its own.
 */
export function homedOn(r: Replica, home: Home): Task[] {
  const all = [...r.tasks.values()].filter((t) => !t.deleted && homedIn(home)(t)).sort(byPosition);
  const ids = new Set(all.map((t) => t.id));
  const kids = new Map<string, Task[]>();
  for (const t of all) {
    if (t.parent_id && ids.has(t.parent_id)) kids.set(t.parent_id, [...(kids.get(t.parent_id) ?? []), t]);
  }
  return all.filter((t) => !(t.parent_id && ids.has(t.parent_id))).flatMap((t) => [t, ...(kids.get(t.id) ?? [])]);
}

/**
 * A free place for a subtask's card: in a column under its parent's card,
 * the first gap going down, as the server's under_spot does; beside the
 * parent when the column is blocked.
 */
export function underSpot(taken: Rect[], size: { w: number; h: number }, parent: Rect): Rect {
  for (let k = 0; k < 24; k++) {
    const c = { x: parent.x, y: parent.y + tall(parent) + GAP + k * (size.h + GAP), ...size };
    if (taken.every((t) => !near(c, t, GAP / 2))) return c;
  }
  return freeSpot(taken, size, parent);
}

/**
 * Puts every task and note homed here on the canvas if it isn't on it yet:
 * where it was before if it had a place, else under its parent for a
 * subtask, else at the next free place. Returns the ones it placed.
 */
export function placeHomed(r: Replica, home: Home): string[] {
  const canvas = canvasId(home.id);
  const on = new Map(cardsOn(r, canvas).map((c) => [c.task.id, c.rect]));
  const missing = homedOn(r, home).filter((t) => !on.has(t.id));
  if (!missing.length) return [];
  ensureCanvas(r, home);
  const size = { w: CARD.w, h: CARD.h };
  for (const t of missing) {
    const before = r.placements.get(placementId(canvas, t.id));
    const parent = t.parent_id ? on.get(t.parent_id) : undefined;
    const at =
      parseRect(before?.rect ?? null) ??
      (parent ? underSpot([...on.values()], size, parent) : freeSpot([...on.values()], size));
    r.edit('placement', placementId(canvas, t.id), { canvas_id: canvas, task_id: t.id, rect: rectText(at), deleted: false });
    on.set(t.id, at);
  }
  return missing.map((t) => t.id);
}

/** Makes the home's canvas if this device hasn't got it, and returns its id. */
export function ensureCanvas(r: Replica, home: Home): string {
  const id = canvasId(home.id);
  const row = r.canvases.get(id);
  if (!row) r.edit('canvas', id, home.kind === 'project' ? { project_id: home.id } : { interest_id: home.id });
  if (!row || row.deleted) r.edit('canvas', id, { deleted: false });
  return id;
}

/** Whether two rects come closer than `margin`. */
function near(a: Rect, b: Rect, margin: number): boolean {
  return (
    a.x < b.x + b.w + margin && b.x < a.x + a.w + margin && a.y < b.y + tall(b) + margin && b.y < a.y + tall(a) + margin
  );
}

/**
 * A free place for a card of `size`: beside `beside` when given (right
 * first, then below, left and above, then further out), else the first gap
 * in rows under and beside what's there, as the server's free_spot does.
 */
export function freeSpot(taken: Rect[], size: { w: number; h: number }, beside?: Rect, gap = GAP): Rect {
  const clear = (c: Rect) => taken.every((t) => !near(c, t, GAP / 2));
  if (beside) {
    const steps: [number, number][] = [];
    for (let dx = -12; dx <= 12; dx++) for (let dy = -12; dy <= 12; dy++) if (dx || dy) steps.push([dx, dy]);
    const side = ([dx, dy]: [number, number]) =>
      dy === 0 && dx > 0 ? 0 : dx === 0 && dy > 0 ? 1 : dy === 0 && dx < 0 ? 2 : dx === 0 && dy < 0 ? 3 : 4;
    steps.sort(
      (a, b) =>
        Math.max(Math.abs(a[0]), Math.abs(a[1])) - Math.max(Math.abs(b[0]), Math.abs(b[1])) ||
        Math.abs(a[0]) + Math.abs(a[1]) - (Math.abs(b[0]) + Math.abs(b[1])) ||
        side(a) - side(b),
    );
    const along = (d: number, start: number, own: number, step: number) =>
      d > 0 ? start + own + gap + (d - 1) * (step + gap) : d < 0 ? start - -d * (step + gap) : start;
    for (const [dx, dy] of steps) {
      const c = { x: along(dx, beside.x, beside.w, size.w), y: along(dy, beside.y, tall(beside), size.h), ...size };
      if (clear(c)) return c;
    }
  }
  const left = taken.length ? Math.min(...taken.map((t) => t.x)) : 0;
  const top = taken.length ? Math.min(...taken.map((t) => t.y)) : 0;
  const right = taken.length ? Math.max(...taken.map((t) => t.x + t.w)) : 4 * (size.w + GAP);
  const cols = Math.max(4, Math.floor((right - left + GAP) / (size.w + GAP)));
  for (let row = 0; ; row++) {
    for (let col = 0; col < cols; col++) {
      const c = { x: left + col * (size.w + GAP), y: top + row * (size.h + GAP), ...size };
      if (clear(c)) return c;
    }
  }
}

/**
 * Puts a task on a canvas at `rect`, or at a free place when left out, and
 * returns where. A task already there moves.
 */
export function place(r: Replica, home: Home, taskId: string, rect?: Rect): Rect {
  const canvas = ensureCanvas(r, home);
  const at =
    rect ??
    freeSpot(
      cardsOn(r, canvas)
        .filter((c) => c.task.id !== taskId)
        .map((c) => c.rect),
      { w: CARD.w, h: CARD.h },
    );
  r.edit('placement', placementId(canvas, taskId), {
    canvas_id: canvas,
    task_id: taskId,
    rect: rectText(at),
    deleted: false,
  });
  return at;
}

/** How far a linked card sits from the one it was made beside, so the line between them shows. */
export const LINKED_GAP = 4 * GAP;

/**
 * Puts a task on the home's canvas at the nearest free place beside another
 * card (right first), far enough off for a line between them, or wherever
 * there's room when that one isn't on it.
 */
export function placeBeside(r: Replica, home: Home, besideId: string, taskId: string): Rect {
  const canvas = ensureCanvas(r, home);
  const others = cardsOn(r, canvas).filter((c) => c.task.id !== taskId);
  const beside = others.find((c) => c.task.id === besideId)?.rect;
  return place(r, home, taskId, freeSpot(others.map((c) => c.rect), { w: CARD.w, h: CARD.h }, beside, LINKED_GAP));
}

/** Puts a task on a canvas centred on a point, on the 16-unit grid; its height fits its content. */
export function placeAt(r: Replica, home: Home, taskId: string, at: { x: number; y: number }): Rect {
  const snap = (n: number) => Math.round(n / 16) * 16;
  return place(r, home, taskId, { x: snap(at.x - CARD.w / 2), y: snap(at.y - CARD.h / 2), w: CARD.w, h: 0 });
}

/** The links whose two tasks are both on the canvas, as lines to draw between them. */
export function linksOn(r: Replica, cards: Card[]): Link[] {
  const on = new Set(cards.map((c) => c.task.id));
  return [...r.links.values()]
    .filter((l) => !l.deleted && l.from_id && l.to_id && l.from_id !== l.to_id && on.has(l.from_id) && on.has(l.to_id))
    .sort((a, b) => a.created - b.created || (a.id < b.id ? -1 : 1));
}

/**
 * Moves cards to new top-left corners, keeping their sizes. A card's
 * subtasks on the canvas come along by the same amount, unless they moved
 * themselves.
 */
export function moveCards(r: Replica, canvas: string, moves: { id: string; x: number; y: number }[]): void {
  const moving = new Set(moves.map((m) => m.id));
  const along: { id: string; x: number; y: number }[] = [];
  for (const m of moves) {
    const from = parseRect(r.placements.get(placementId(canvas, m.id))?.rect ?? null);
    if (!from) continue;
    for (const c of cardsOn(r, canvas)) {
      if (c.task.parent_id === m.id && !moving.has(c.task.id)) {
        along.push({ id: c.task.id, x: c.rect.x + m.x - from.x, y: c.rect.y + m.y - from.y });
      }
    }
  }
  for (const m of [...moves, ...along]) {
    const p = r.placements.get(placementId(canvas, m.id));
    const rect = p && !p.deleted ? parseRect(p.rect) : null;
    if (!rect) continue;
    r.edit('placement', p!.id, { rect: rectText({ ...rect, x: m.x, y: m.y }) });
  }
}

/** Gives a card a new box. */
export function resizeCard(r: Replica, canvas: string, taskId: string, box: Rect): void {
  const p = r.placements.get(placementId(canvas, taskId));
  if (p && !p.deleted) r.edit('placement', p.id, { rect: rectText(box) });
}

/** Takes cards off a canvas; the tasks stay. Returns a function that puts them back. */
export function unplace(r: Replica, canvas: string, taskIds: string[]): () => void {
  const gone = taskIds
    .map((id) => r.placements.get(placementId(canvas, id)))
    .filter((p): p is Placement => !!p && !p.deleted);
  for (const p of gone) r.edit('placement', p.id, { deleted: true });
  return () => {
    for (const p of gone) r.edit('placement', p.id, { deleted: false });
  };
}
