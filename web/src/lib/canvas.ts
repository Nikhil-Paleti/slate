// Canvases: a project's or an interest's tasks and notes laid out on a
// plane. A task sits on a canvas through a placement holding its rect,
// "x,y,w,h". Ids are worked out the same way as the server (src/engine.rs),
// so a canvas opened, or a card placed, on two devices offline is one row.

import { ownArchived } from './archive';
import { ownIn } from './areas';
import { linksOf, stableId, type Role } from './links';
import type { Replica } from './replica.svelte';
import type { Frame, Link, Placement, Task } from './types';

/**
 * A card's width, and the height to keep free for one when nothing has
 * sized it: such a card is stored with a height of 0 and fits its content.
 */
export const CARD = { w: 232, h: 128 } as const;
/**
 * Whether a note was given a height of its own. The server saved every card
 * it placed as 232 by 96 before it learned to save 0, so that exact size
 * counts as none: the note fits its content.
 */
export const sizedNote = (r: Rect) => r.h > 0 && !(r.w === CARD.w && r.h === 96);
/** The space left between cards. */
export const GAP = 24;
/** Room for a frame's header above its cards, as on the server. */
export const FRAME_HEADER = 48;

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
const tall = (r: Rect) => (sizedNote(r) ? r.h : CARD.h);

/** Top to bottom in bands half a card high, then left to right. */
const readingOrder = (a: Rect, b: Rect) => Math.floor(a.y / (CARD.h / 2)) - Math.floor(b.y / (CARD.h / 2)) || a.x - b.x;

/** The live cards on a canvas, in reading order. */
export function cardsOn(r: Replica, canvas: string): Card[] {
  const out: Card[] = [];
  for (const p of r.placements.values()) {
    if (p.deleted || p.canvas_id !== canvas || !p.task_id) continue;
    const task = r.tasks.get(p.task_id);
    const rect = parseRect(p.rect);
    // Archived work is off the canvas, but keeps its place for when it's brought back.
    if (!task || task.deleted || ownArchived(task, r) || !rect) continue;
    out.push({ task, placement: p, rect });
  }
  return out.sort((a, b) => readingOrder(a.rect, b.rect));
}

/** Whether a task's home is this project or interest. */
/**
 * Whether work always shows on this home's canvas: a project's own, or work
 * put in the interest itself, first or besides another. What's in an
 * interest only through its project shows on the project's canvas alone,
 * the same one from every interest (src/canvas.rs has the same rule).
 */
export const homedIn = (r: Pick<Replica, 'moreAreas'>, home: Home, t: Task): boolean =>
  home.kind === 'project' ? t.project_id === home.id : ownIn(t, home.id, r);

const byPosition = (a: Task, b: Task) =>
  a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created;

/**
 * Every task and note homed here, done ones too, in their own order, each
 * subtask right after its parent; a subtask whose parent lives elsewhere
 * stands on its own.
 */
export function homedOn(r: Replica, home: Home): Task[] {
  // Archived work, or work whose parent is, stays off; its home being archived doesn't count here.
  const all = [...r.tasks.values()]
    .filter((t) => !t.deleted && !ownArchived(t, r) && homedIn(r, home, t))
    .sort(byPosition);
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
    const at = parseRect(before?.rect ?? null) ?? {
      ...(parent ? underSpot([...on.values()], size, parent) : freeSpot([...on.values()], size)),
      h: 0,
    };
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
  const at = rect ?? {
    ...freeSpot(
      cardsOn(r, canvas)
        .filter((c) => c.task.id !== taskId)
        .map((c) => c.rect),
      { w: CARD.w, h: CARD.h },
    ),
    h: 0,
  };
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
  const at = freeSpot(others.map((c) => c.rect), { w: CARD.w, h: CARD.h }, beside, LINKED_GAP);
  return place(r, home, taskId, { ...at, h: 0 });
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

/** Work a card is linked to that isn't on its canvas, and how: once each, however many links go to it. */
export interface OffLink {
  other: Task;
  roles: Role[];
}

/** What each card is linked to off this canvas, by the card's task: only cards that have any. Deleted work is left out. */
export function linksOff(r: Replica, cards: Card[]): Map<string, OffLink[]> {
  const on = new Set(cards.map((c) => c.task.id));
  // Only links with one end here, so a big canvas goes over all of them once.
  const out = [...r.links.values()].filter(
    (l) => !l.deleted && l.from_id && l.to_id && on.has(l.from_id) !== on.has(l.to_id),
  );
  const off = new Map<string, OffLink[]>();
  for (const id of new Set(out.map((l) => (on.has(l.from_id!) ? l.from_id! : l.to_id!)))) {
    const each = new Map<string, OffLink>();
    for (const { other, role } of linksOf(out, r.tasks, id)) {
      const seen = each.get(other.id);
      if (!seen) each.set(other.id, { other, roles: [role] });
      else if (!seen.roles.includes(role)) seen.roles.push(role);
    }
    if (each.size) off.set(id, [...each.values()]);
  }
  return off;
}

/** Each subtask on the canvas whose parent is on it too: the fixed lines to draw between them. */
export function parentLines(cards: Card[]): { parent: string; child: string }[] {
  const on = new Set(cards.map((c) => c.task.id));
  return cards
    .filter((c) => c.task.parent_id && on.has(c.task.parent_id))
    .map((c) => ({ parent: c.task.parent_id!, child: c.task.id }));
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

/** A frame on a canvas, where it sits. */
export interface PlacedFrame {
  frame: Frame;
  rect: Rect;
}

/** The live frames on a canvas, in reading order: a later one is drawn over an earlier one. */
export function framesOn(r: Replica, canvas: string): PlacedFrame[] {
  const out: PlacedFrame[] = [];
  for (const frame of r.frames.values()) {
    if (frame.deleted || frame.canvas_id !== canvas) continue;
    const rect = parseRect(frame.rect);
    if (rect && rect.h > 0) out.push({ frame, rect });
  }
  return out.sort((a, b) => readingOrder(a.rect, b.rect));
}

/** Whether a frame's rect holds a card's middle, as the server works it out. */
export function holds(frame: Rect, card: Rect): boolean {
  const mx = card.x + card.w / 2;
  const my = card.y + tall(card) / 2;
  return mx >= frame.x && mx < frame.x + frame.w && my >= frame.y && my < frame.y + frame.h;
}

/** The frame a card sits in, if any: the last one drawn wins, as on screen. */
export function frameOf(frames: PlacedFrame[], card: Rect): PlacedFrame | undefined {
  for (let i = frames.length - 1; i >= 0; i--) if (holds(frames[i]!.rect, card)) return frames[i];
  return undefined;
}

/** Moves frames to new top left corners; their size stays. Ids that aren't frames are skipped. */
export function moveFrames(r: Replica, moves: { id: string; x: number; y: number }[]): void {
  for (const m of moves) {
    const f = r.frames.get(m.id);
    const rect = f && !f.deleted ? parseRect(f.rect) : null;
    if (rect) r.edit('frame', f!.id, { rect: rectText({ ...rect, x: m.x, y: m.y }) });
  }
}

/** Gives a frame a new box. */
export function resizeFrame(r: Replica, id: string, box: Rect): void {
  const f = r.frames.get(id);
  if (f && !f.deleted) r.edit('frame', id, { rect: rectText(box) });
}

/** Removes frames; the cards in them stay where they are. Returns a function that puts them back. */
export function removeFrames(r: Replica, ids: string[]): () => void {
  const gone = ids.map((id) => r.frames.get(id)).filter((f): f is Frame => !!f && !f.deleted);
  for (const f of gone) r.edit('frame', f.id, { deleted: true });
  return () => {
    for (const f of gone) r.edit('frame', f.id, { deleted: false });
  };
}

/** A frame snug around some cards: a gap at the sides and bottom, its header above. */
export function frameAround(cards: Rect[]): Rect {
  const left = Math.min(...cards.map((c) => c.x));
  const top = Math.min(...cards.map((c) => c.y));
  const right = Math.max(...cards.map((c) => c.x + c.w));
  const bottom = Math.max(...cards.map((c) => c.y + tall(c)));
  return { x: left - GAP, y: top - FRAME_HEADER, w: right - left + 2 * GAP, h: bottom - top + FRAME_HEADER + GAP };
}

/** An empty frame centered on a point, with room for two rows of three cards. */
export function frameAt(center: { x: number; y: number }): Rect {
  const w = GAP + 3 * (CARD.w + GAP);
  const h = FRAME_HEADER + 2 * (CARD.h + GAP);
  return { x: Math.round(center.x - w / 2), y: Math.round(center.y - h / 2), w, h };
}

/** Draws a new, unnamed frame on a home's canvas, and returns its id. */
export function addFrame(r: Replica, home: Home, rect: Rect): string {
  const canvas = ensureCanvas(r, home);
  return r.create('frame', { canvas_id: canvas, name: '', color: '', rect: rectText(rect), lane: null });
}

/** Room between arranged cards, enough for a link's label to show between them. */
export const ARRANGE_GAP = 72;
/** How many card widths a row of arranged cards runs to before it wraps. */
const ARRANGE_COLUMNS = 4;

/** A parent and the subtasks that hang under it, laid out as one block. */
interface Family {
  parent: Card;
  kids: Card[];
}

/**
 * Cards as families, each subtask with its parent when they're together,
 * gathered into runs of families linked to each other. Runs come in reading
 * order of their first family, and inside a run each family follows one
 * it's linked to, so linked cards stay near each other.
 */
function families(cards: Card[], links: Link[] = []): Family[][] {
  const ids = new Set(cards.map((c) => c.task.id));
  const kids = new Map<string, Card[]>();
  const top: Card[] = [];
  for (const c of cards) {
    const p = c.task.parent_id;
    if (p && ids.has(p)) kids.set(p, [...(kids.get(p) ?? []), c]);
    else top.push(c);
  }
  const fams = top.map((parent) => ({ parent, kids: kids.get(parent.task.id) ?? [] }));
  const familyOf = new Map<string, Family>();
  for (const f of fams) for (const c of [f.parent, ...f.kids]) familyOf.set(c.task.id, f);
  const near = new Map<Family, Set<Family>>(fams.map((f) => [f, new Set()]));
  for (const l of links) {
    const a = familyOf.get(l.from_id ?? '');
    const b = familyOf.get(l.to_id ?? '');
    if (a && b && a !== b) near.get(a)!.add(b), near.get(b)!.add(a);
  }
  const runs: Family[][] = [];
  const seen = new Set<Family>();
  const visit = (f: Family, run: Family[]) => {
    if (seen.has(f)) return;
    seen.add(f);
    run.push(f);
    for (const g of fams) if (near.get(f)!.has(g)) visit(g, run);
  };
  for (const f of fams) {
    if (seen.has(f)) continue;
    const run: Family[] = [];
    visit(f, run);
    runs.push(run);
  }
  return runs;
}

/**
 * Lays families out from `at`: each parent with its subtasks in a row under
 * it, families side by side until a row reaches `wrap` wide. A run of linked
 * families starts a new row rather than break across one, when it fits in
 * a row. Returns where each card goes and the size it all takes.
 */
function layOut(
  runs: Family[][],
  at: { x: number; y: number },
  wrap: number,
  height: (c: Card) => number,
): { moves: Map<string, Rect>; w: number; h: number } {
  const moves = new Map<string, Rect>();
  const block = (f: Family) => {
    const kidsWide = f.kids.reduce((w, k) => w + k.rect.w, 0) + Math.max(0, f.kids.length - 1) * GAP;
    const kidsTall = Math.max(0, ...f.kids.map(height));
    return {
      f,
      w: Math.max(f.parent.rect.w, kidsWide),
      h: height(f.parent) + (f.kids.length ? ARRANGE_GAP + kidsTall : 0),
    };
  };
  const blocks = runs.flatMap((run) => {
    const bs = run.map(block);
    const wide = bs.reduce((w, b) => w + b.w, 0) + (bs.length - 1) * ARRANGE_GAP;
    return bs.map((b, i) => ({ ...b, runWide: i === 0 ? wide : 0 }));
  });
  let x = 0;
  let y = 0;
  let rowH = 0;
  let w = 0;
  for (const b of blocks) {
    const room = b.runWide && b.runWide <= wrap ? b.runWide : b.w;
    if (x > 0 && x + room > wrap) {
      x = 0;
      y += rowH + ARRANGE_GAP;
      rowH = 0;
    }
    moves.set(b.f.parent.task.id, { ...b.f.parent.rect, x: at.x + x, y: at.y + y });
    let kx = at.x + x;
    const ky = at.y + y + height(b.f.parent) + ARRANGE_GAP;
    for (const k of b.f.kids) {
      moves.set(k.task.id, { ...k.rect, x: kx, y: ky });
      kx += k.rect.w + GAP;
    }
    w = Math.max(w, x + b.w);
    rowH = Math.max(rowH, b.h);
    x += b.w + ARRANGE_GAP;
  }
  return { moves, w, h: blocks.length ? y + rowH : 0 };
}

/**
 * Tidies a canvas. Frames go side by side in reading order from where the
 * first one is, each sized to hold its cards, and the cards in no frame go
 * in rows under them. Cards keep their reading order, and each parent has
 * its subtasks in a row under it. Cards and frames sit far enough apart for
 * a link's label to show between them. `height` gives a card's height as
 * drawn, where known. Returns a function that puts every card and frame back.
 */
export function arrange(r: Replica, canvas: string, height?: (taskId: string) => number | undefined): () => void {
  const frames = framesOn(r, canvas);
  const cards = cardsOn(r, canvas);
  // A card is measured at the detail it was drawn at, which can be less than at 100%: keep at least its room.
  const tallOf = (c: Card) => Math.max(height?.(c.task.id) ?? 0, tall(c.rect));
  const links = linksOn(r, cards);
  const before = new Map<string, { entity: 'placement' | 'frame'; id: string; rect: string | null }>();
  const keep = (entity: 'placement' | 'frame', id: string, rect: string | null) => {
    if (!before.has(`${entity}:${id}`)) before.set(`${entity}:${id}`, { entity, id, rect });
  };
  const inFrame = new Map<string, Card[]>(frames.map((f) => [f.frame.id, []]));
  const loose: Card[] = [];
  for (const c of cards) {
    const f = frameOf(frames, c.rect);
    if (f) inFrame.get(f.frame.id)!.push(c);
    else loose.push(c);
  }
  const place = (moves: Map<string, Rect>) => {
    for (const [id, rect] of moves) {
      const p = r.placements.get(placementId(canvas, id))!;
      keep('placement', p.id, p.rect);
      r.edit('placement', p.id, { rect: rectText(rect) });
    }
  };
  const wrap = ARRANGE_COLUMNS * CARD.w + (ARRANGE_COLUMNS - 1) * ARRANGE_GAP;
  const start = frames.length
    ? { x: Math.min(...frames.map((f) => f.rect.x)), y: Math.min(...frames.map((f) => f.rect.y)) }
    : cards.length
      ? { x: Math.min(...cards.map((c) => c.rect.x)), y: Math.min(...cards.map((c) => c.rect.y)) }
      : { x: 0, y: 0 };
  let x = start.x;
  let bottom = start.y;
  for (const f of frames) {
    const fams = families(inFrame.get(f.frame.id)!, links);
    const columns = Math.min(ARRANGE_COLUMNS - 1, Math.max(1, fams.flat().length));
    const inner = layOut(fams, { x: x + GAP, y: start.y + FRAME_HEADER }, columns * CARD.w + (columns - 1) * ARRANGE_GAP, tallOf);
    place(inner.moves);
    const rect = { x, y: start.y, w: Math.max(CARD.w, inner.w) + 2 * GAP, h: FRAME_HEADER + Math.max(CARD.h, inner.h) + GAP };
    keep('frame', f.frame.id, f.frame.rect);
    r.edit('frame', f.frame.id, { rect: rectText(rect) });
    x += rect.w + ARRANGE_GAP;
    bottom = Math.max(bottom, rect.y + rect.h);
  }
  if (loose.length) {
    // Twice the room under the frames, for the labels of links that leave them.
    const y = frames.length ? bottom + 2 * ARRANGE_GAP : start.y;
    place(layOut(families(loose, links), { x: start.x, y }, wrap, tallOf).moves);
  }
  return () => {
    for (const b of before.values()) r.edit(b.entity, b.id, { rect: b.rect });
  };
}

/**
 * Everything on a canvas as one box. mica's fit keeps it clear of the bars
 * and minimap drawn over the canvas's edges. `height` gives a card's height
 * as drawn, where known: a card never on screen counts 0 high to mica.
 */
export function shownBounds(r: Replica, canvas: string, height?: (taskId: string) => number | undefined): Rect | null {
  const boxes = [
    ...cardsOn(r, canvas).map((c) => ({ ...c.rect, h: height?.(c.task.id) || tall(c.rect) })),
    ...framesOn(r, canvas).map((f) => f.rect),
  ];
  if (!boxes.length) return null;
  const x = Math.min(...boxes.map((b) => b.x));
  const y = Math.min(...boxes.map((b) => b.y));
  const w = Math.max(...boxes.map((b) => b.x + b.w)) - x;
  const h = Math.max(...boxes.map((b) => b.y + b.h)) - y;
  return { x, y, w, h };
}

/**
 * Moves a card into a frame, at the first free place in its rows, or out of
 * every frame when `frameId` is null; its subtasks on the canvas come along.
 * A frame with no room left grows down by a row. Returns a function that
 * puts the card, its subtasks and the frame back.
 */
export function moveToFrame(r: Replica, canvas: string, taskId: string, frameId: string | null): () => void {
  const cards = cardsOn(r, canvas);
  const card = cards.find((c) => c.task.id === taskId);
  if (!card) return () => {};
  const frames = framesOn(r, canvas);
  if ((frameOf(frames, card.rect)?.frame.id ?? null) === frameId) return () => {};
  const others = cards.filter((c) => c.task.id !== taskId && c.task.parent_id !== taskId).map((c) => c.rect);
  const size = { w: CARD.w, h: CARD.h };
  const target = frames.find((f) => f.frame.id === frameId);
  let at: Rect;
  let grew: Rect | null = null;
  if (target) {
    const f = target.rect;
    const cols = Math.max(1, Math.floor((f.w - GAP) / (CARD.w + GAP)));
    const slot = (row: number, col: number) => ({
      x: f.x + GAP + col * (CARD.w + GAP),
      y: f.y + FRAME_HEADER + row * (CARD.h + GAP),
      ...size,
    });
    const clear = (c: Rect) => others.every((t) => !near(c, t, GAP / 2));
    let found: Rect | undefined;
    for (let row = 0; !found; row++) {
      for (let col = 0; col < cols && !found; col++) if (clear(slot(row, col))) found = slot(row, col);
    }
    at = found!;
    // No room left in it: the frame grows down to take the card.
    const bottom = at.y + CARD.h + GAP;
    if (bottom > f.y + f.h) {
      grew = f;
      r.edit('frame', target.frame.id, { rect: rectText({ ...f, h: bottom - f.y }) });
    }
  } else {
    at = freeSpot([...others, ...frames.map((f) => f.rect)], size);
  }
  moveCards(r, canvas, [{ id: taskId, x: at.x, y: at.y }]);
  return () => {
    moveCards(r, canvas, [{ id: taskId, x: card.rect.x, y: card.rect.y }]);
    if (grew && target) r.edit('frame', target.frame.id, { rect: rectText(grew) });
  };
}
