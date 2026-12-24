// Canvases: a topic's or a space's tasks and notes laid out on a
// plane. A task sits on a canvas through a placement holding its rect,
// "x,y,w,h". Ids are worked out the same way as the server (src/engine.rs),
// so a canvas opened, or a card placed, on two devices offline is one row.

import { ownIn } from './space-items';
import { isLive, linksOf, oldestFirst, stableId, type Role } from './links';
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
  kind: 'topic' | 'space';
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
    if (!task || task.deleted || task.archived_at != null || !rect) continue;
    out.push({ task, placement: p, rect });
  }
  return out.sort((a, b) => readingOrder(a.rect, b.rect));
}

/** Whether a task's home is this topic or space. */
/**
 * Whether work always shows on this home's canvas: a topic's own, or work
 * put in the space itself, first or besides another. What's in a
 * space only through its topic shows on the topic's canvas alone,
 * the same one from every space (src/canvas.rs has the same rule).
 */
export const homedIn = (r: Pick<Replica, 'moreSpaces' | 'topics' | 'spaces'>, home: Home, t: Task): boolean =>
  home.kind === 'topic' ? t.topic_id === home.id : ownIn(t, home.id, r);

const byPosition = (a: Task, b: Task) =>
  a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created;

/** Every task and note homed here, done ones too, in their own order. */
export function homedOn(r: Replica, home: Home): Task[] {
  // Archived work stays off; its home being archived doesn't count here.
  return [...r.tasks.values()].filter((t) => !t.deleted && t.archived_at == null && homedIn(r, home, t)).sort(byPosition);
}

/**
 * Puts every task and note homed here on the canvas if it isn't on it yet:
 * where it was before if it had a place, else at the next free place.
 * Returns the ones it placed.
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
    const at = parseRect(before?.rect ?? null) ?? { ...freeSpot([...on.values()], size), h: 0 };
    r.edit('placement', placementId(canvas, t.id), { canvas_id: canvas, task_id: t.id, rect: rectText(at), deleted: false });
    on.set(t.id, at);
  }
  return missing.map((t) => t.id);
}

/** Makes the home's canvas if this device hasn't got it, and returns its id. */
export function ensureCanvas(r: Replica, home: Home): string {
  const id = canvasId(home.id);
  const row = r.canvases.get(id);
  if (!row) r.edit('canvas', id, home.kind === 'topic' ? { topic_id: home.id } : { space_id: home.id });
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

/** The links whose two tasks are both on the canvas, as lines to draw between them: one for two tasks, and blocking wins. */
export function linksOn(r: Replica, cards: Card[]): Link[] {
  const on = new Set(cards.map((c) => c.task.id));
  const lines = new Map<string, Link>();
  for (const l of [...r.links.values()].filter(isLive).sort(oldestFirst)) {
    if (!on.has(l.from_id!) || !on.has(l.to_id!)) continue;
    const pair = [l.from_id, l.to_id].sort().join('|');
    const seen = lines.get(pair);
    if (!seen || (l.kind === 'blocks' && seen.kind !== 'blocks')) lines.set(pair, l);
  }
  return [...lines.values()];
}

/** Work a card is linked to that isn't on its canvas, and how. */
export interface OffLink {
  other: Task;
  role: Role;
}

/** What each card is linked to off this canvas, by the card's task: only cards that have any. Deleted work is left out. */
export function linksOff(r: Replica, cards: Card[]): Map<string, OffLink[]> {
  const on = new Set(cards.map((c) => c.task.id));
  // Only links with one end here, so a big canvas goes over all of them once.
  const out = [...r.links.values()].filter(
    (l) => isLive(l) && on.has(l.from_id!) !== on.has(l.to_id!),
  );
  const off = new Map<string, OffLink[]>();
  for (const id of new Set(out.map((l) => (on.has(l.from_id!) ? l.from_id! : l.to_id!)))) {
    const each = linksOf(out, r.tasks, id).map(({ other, role }) => ({ other, role }));
    if (each.length) off.set(id, each);
  }
  return off;
}

/** Moves cards to new top-left corners, keeping their sizes. */
export function moveCards(r: Replica, canvas: string, moves: { id: string; x: number; y: number }[]): void {
  for (const m of moves) {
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

/**
 * Cards gathered into runs of cards linked to each other. Runs come in
 * reading order of their first card, and inside a run each card follows one
 * it's linked to, so linked cards stay near each other.
 */
function runsOf(cards: Card[], links: Link[] = []): Card[][] {
  const near = new Map<string, Set<string>>(cards.map((c) => [c.task.id, new Set()]));
  for (const { from_id: a, to_id: b } of links) {
    if (a && b && near.has(a) && near.has(b)) near.get(a)!.add(b), near.get(b)!.add(a);
  }
  const runs: Card[][] = [];
  const seen = new Set<Card>();
  const visit = (c: Card, run: Card[]) => {
    if (seen.has(c)) return;
    seen.add(c);
    run.push(c);
    for (const other of cards) if (near.get(c.task.id)!.has(other.task.id)) visit(other, run);
  };
  for (const c of cards) {
    if (seen.has(c)) continue;
    const run: Card[] = [];
    visit(c, run);
    runs.push(run);
  }
  return runs;
}

/**
 * Lays cards out from `at`, side by side until a row reaches `wrap` wide. A
 * run of linked cards starts a new row rather than break across one, when it
 * fits in a row. Returns where each card goes and the size it all takes.
 */
function layOut(
  runs: Card[][],
  at: { x: number; y: number },
  wrap: number,
  height: (c: Card) => number,
): { moves: Map<string, Rect>; w: number; h: number } {
  const moves = new Map<string, Rect>();
  let x = 0;
  let y = 0;
  let rowH = 0;
  let w = 0;
  for (const run of runs) {
    const wide = run.reduce((sum, c) => sum + c.rect.w, 0) + (run.length - 1) * ARRANGE_GAP;
    run.forEach((c, i) => {
      const room = i === 0 && wide <= wrap ? wide : c.rect.w;
      if (x > 0 && x + room > wrap) {
        x = 0;
        y += rowH + ARRANGE_GAP;
        rowH = 0;
      }
      moves.set(c.task.id, { ...c.rect, x: at.x + x, y: at.y + y });
      w = Math.max(w, x + c.rect.w);
      rowH = Math.max(rowH, height(c));
      x += c.rect.w + ARRANGE_GAP;
    });
  }
  return { moves, w, h: moves.size ? y + rowH : 0 };
}

/**
 * Tidies a canvas. Frames go side by side in reading order from where the
 * first one is, each sized to hold its cards, and the cards in no frame go
 * in rows under them. Cards keep their reading order, linked ones near each
 * other. Cards and frames sit far enough apart for a link's label to show
 * between them. `height` gives a card's height as drawn, where known.
 * Returns a function that puts every card and frame back.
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
    const runs = runsOf(inFrame.get(f.frame.id)!, links);
    const columns = Math.min(ARRANGE_COLUMNS - 1, Math.max(1, runs.flat().length));
    const inner = layOut(runs, { x: x + GAP, y: start.y + FRAME_HEADER }, columns * CARD.w + (columns - 1) * ARRANGE_GAP, tallOf);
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
    place(layOut(runsOf(loose, links), { x: start.x, y }, wrap, tallOf).moves);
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
 * every frame when `frameId` is null. A frame with no room left grows down
 * by a row. Returns a function that puts the card and the frame back.
 */
export function moveToFrame(r: Replica, canvas: string, taskId: string, frameId: string | null): () => void {
  const cards = cardsOn(r, canvas);
  const card = cards.find((c) => c.task.id === taskId);
  if (!card) return () => {};
  const frames = framesOn(r, canvas);
  if ((frameOf(frames, card.rect)?.frame.id ?? null) === frameId) return () => {};
  const others = cards.filter((c) => c.task.id !== taskId).map((c) => c.rect);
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
