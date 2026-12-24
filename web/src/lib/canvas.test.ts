import { describe, expect, it } from 'vitest';
import {
  CARD,
  ARRANGE_GAP,
  FRAME_HEADER,
  arrange,
  GAP,
  LINKED_GAP,
  canvasId,
  cardsOn,
  frameOf,
  framesOn,
  freeSpot,
  homedOn,
  placeHomed,
  linksOff,
  linksOn,
  placeBeside,
  moveCards,
  moveFrames,
  moveToFrame,
  parseRect,
  place,
  placementId,
  rectText,
  shownBounds,
  removeFrames,
  resizeCard,
  resizeFrame,
  unplace,
} from './canvas';
import { addSpace, removeSpace, setSpaces } from './space-items';
import { archiveTask, restore, setTopic, setStatus } from './actions';
import { addLink, linksOf } from './links';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

const home = { kind: 'topic', id: 'p' } as const;

function replica() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('task', 'a', { topic_id: 'p', title: 'Read the paper', status: null });
  r.edit('task', 'b', { topic_id: 'p', title: 'Try it', status: 'todo' });
  r.edit('task', 'c', { topic_id: 'p', title: 'Shipped', status: 'done' });
  r.edit('task', 'd', { topic_id: 'p', title: 'A step', parent_id: 'b', status: 'todo' });
  r.edit('task', 'e', { topic_id: 'q', title: 'Elsewhere', status: 'todo' });
  return r;
}

describe('canvas', () => {
  it('works out ids the way the server does', () => {
    expect(canvasId('k')).toBe('canvas_k');
    // From the server's placement_id (src/engine.rs).
    expect(placementId('canvas_k', 'a')).toBe('place_70dd0249b2abfc74f7da5af232837f6f');
  });

  it('reads and writes rects', () => {
    expect(parseRect('10,-20,300,0')).toEqual({ x: 10, y: -20, w: 300, h: 0 });
    expect(parseRect('5,6,0,0')).toEqual({ x: 5, y: 6, w: CARD.w, h: 0 });
    expect(parseRect('1,2,3')).toBeNull();
    expect(parseRect(null)).toBeNull();
    expect(rectText({ x: 1.4, y: 2.6, w: 232, h: 0 })).toBe('1,3,232,0');
  });

  it('places cards at free spots and moves them', () => {
    const r = replica();
    const first = place(r, home, 'a');
    expect(first).toEqual({ x: 0, y: 0, w: CARD.w, h: 0 });
    expect(r.canvases.get('canvas_p')).toMatchObject({ topic_id: 'p', deleted: false });
    const second = place(r, home, 'b');
    expect(second.x).toBe(CARD.w + GAP);
    const on = cardsOn(r, 'canvas_p');
    expect(on.map((c) => c.task.id)).toEqual(['a', 'b']);

    moveCards(r, 'canvas_p', [{ id: 'a', x: 600, y: 40 }]);
    resizeCard(r, 'canvas_p', 'b', { x: 0, y: 200, w: 320, h: 160 });
    expect(cardsOn(r, 'canvas_p').map((c) => [c.task.id, rectText(c.rect)])).toEqual([
      ['a', '600,40,232,0'],
      ['b', '0,200,320,160'],
    ]);

    const putBack = unplace(r, 'canvas_p', ['a']);
    expect(cardsOn(r, 'canvas_p').map((c) => c.task.id)).toEqual(['b']);
    putBack();
    expect(cardsOn(r, 'canvas_p').map((c) => c.task.id)).toEqual(['a', 'b']);
  });

  it('leaves out deleted tasks', () => {
    const r = replica();
    place(r, home, 'a');
    r.edit('task', 'a', { deleted: true });
    expect(cardsOn(r, 'canvas_p')).toEqual([]);
  });

  it('finds room beside a card or under what is there', () => {
    const a = { x: 0, y: 0, w: CARD.w, h: CARD.h };
    expect(freeSpot([a], CARD, a)).toEqual({ x: CARD.w + GAP, y: 0, ...CARD });
    const right = { x: CARD.w + GAP, y: 0, ...CARD };
    expect(freeSpot([a, right], CARD, a)).toEqual({ x: 0, y: CARD.h + GAP, ...CARD });
    const row = [0, 1, 2, 3].map((i) => ({ x: i * (CARD.w + GAP), y: 0, ...CARD }));
    expect(freeSpot(row, CARD)).toEqual({ x: 0, y: CARD.h + GAP, ...CARD });
  });

  it('puts a card beside another, or anywhere when that one is not on the canvas', () => {
    const r = replica();
    place(r, home, 'a', { x: 100, y: 50, ...CARD });
    expect(placeBeside(r, home, 'a', 'b')).toEqual({ x: 100 + CARD.w + LINKED_GAP, y: 50, w: CARD.w, h: 0 });
    expect(placeBeside(r, home, 'e', 'c')).not.toBeNull();
    expect(cardsOn(r, 'canvas_p').map((c) => c.task.id).sort()).toEqual(['a', 'b', 'c']);
  });

  it('draws only the links whose two tasks are on the canvas', () => {
    const r = replica();
    place(r, home, 'a');
    place(r, home, 'b');
    r.edit('link', 'l1', { from_id: 'a', to_id: 'b', kind: 'relates' });
    r.edit('link', 'l2', { from_id: 'a', to_id: 'e', kind: 'blocks' });
    r.edit('link', 'l3', { from_id: 'b', to_id: 'a', kind: 'source', deleted: true });
    const lines = () => linksOn(r, cardsOn(r, 'canvas_p')).map((l) => l.id);
    expect(lines()).toEqual(['l1']);
    // Two cards have one line, and blocking wins.
    r.edit('link', 'l4', { from_id: 'b', to_id: 'a', kind: 'blocks' });
    expect(lines()).toEqual(['l4']);
  });

  it('lists all the work homed here, done too, each subtask after its parent', () => {
    expect(homedOn(replica(), home).map((t) => t.id)).toEqual(['a', 'b', 'd', 'c']);
  });

  it('puts all the work homed here on the canvas, subtasks under their parent', () => {
    const r = replica();
    place(r, home, 'b', { x: 0, y: 0, ...CARD });
    expect(placeHomed(r, home)).toEqual(['a', 'd', 'c']);
    const at = new Map(cardsOn(r, 'canvas_p').map((c) => [c.task.id, c.rect]));
    expect([...at.keys()].sort()).toEqual(['a', 'b', 'c', 'd']);
    expect(at.get('d')).toEqual({ x: 0, y: CARD.h + GAP, w: CARD.w, h: 0 });
    // Nothing more the next time; a card that was taken off comes back where it was.
    expect(placeHomed(r, home)).toEqual([]);
    unplace(r, 'canvas_p', ['c']);
    const was = at.get('c');
    expect(placeHomed(r, home)).toEqual(['c']);
    expect(cardsOn(r, 'canvas_p').find((c) => c.task.id === 'c')?.rect).toEqual(was);
  });

  it('brings a card’s subtasks along when it moves', () => {
    const r = replica();
    place(r, home, 'b', { x: 0, y: 0, ...CARD });
    place(r, home, 'd', { x: 0, y: 120, ...CARD });
    moveCards(r, 'canvas_p', [{ id: 'b', x: 40, y: 16 }]);
    const at = new Map(cardsOn(r, 'canvas_p').map((c) => [c.task.id, c.rect]));
    expect(at.get('d')).toMatchObject({ x: 40, y: 136 });
    // A subtask moved with its parent goes where it was dropped.
    moveCards(r, 'canvas_p', [
      { id: 'b', x: 0, y: 0 },
      { id: 'd', x: 400, y: 0 },
    ]);
    expect(cardsOn(r, 'canvas_p').find((c) => c.task.id === 'd')?.rect).toMatchObject({ x: 400, y: 0 });
  });

  it('reads a canvas’s frames in reading order and finds the one a card sits in', () => {
    const r = replica();
    const c = canvasId('p');
    r.edit('frame', 'f2', { canvas_id: c, name: 'Later', rect: '0,400,600,300' });
    r.edit('frame', 'f1', { canvas_id: c, name: 'Reading', rect: '0,0,600,300' });
    r.edit('frame', 'f3', { canvas_id: 'canvas_q', name: 'Elsewhere', rect: '0,0,600,300' });
    r.edit('frame', 'f4', { canvas_id: c, name: 'Gone', rect: '0,0,600,300', deleted: true });
    const frames = framesOn(r, c);
    expect(frames.map((f) => f.frame.id)).toEqual(['f1', 'f2']);
    // A card is in the frame that holds its middle; one that fits its content counts a card high.
    expect(frameOf(frames, { x: 20, y: 40, w: CARD.w, h: 0 })?.frame.id).toBe('f1');
    expect(frameOf(frames, { x: 20, y: 420, w: CARD.w, h: 0 })?.frame.id).toBe('f2');
    expect(frameOf(frames, { x: 500, y: 250, w: CARD.w, h: CARD.h })).toBeUndefined();
  });

  it('moves and resizes a frame, and removes it with a way back', () => {
    const r = replica();
    const c = canvasId('p');
    r.edit('frame', 'f', { canvas_id: c, name: 'Reading', rect: '0,0,600,300' });
    moveFrames(r, [
      { id: 'f', x: 40, y: 80 },
      { id: 'a', x: 1, y: 1 },
    ]);
    expect(r.frames.get('f')!.rect).toBe('40,80,600,300');
    resizeFrame(r, 'f', { x: 40, y: 80, w: 700, h: 360 });
    expect(r.frames.get('f')!.rect).toBe('40,80,700,360');
    const back = removeFrames(r, ['f', 'a']);
    expect(framesOn(r, c)).toEqual([]);
    back();
    expect(framesOn(r, c).map((f) => f.frame.id)).toEqual(['f']);
  });

  it('arranges frames side by side, each parent with its subtasks under it, loose cards below, with a way back', () => {
    const r = replica();
    const c = canvasId('p');
    // One frame holding b, its subtask d and a; c loose.
    r.edit('frame', 'f', { canvas_id: c, name: 'Kitchen', rect: '0,0,560,200' });
    place(r, home, 'a', { x: 300, y: 60, w: CARD.w, h: 0 });
    place(r, home, 'b', { x: 30, y: 50, w: CARD.w, h: 0 });
    place(r, home, 'd', { x: 40, y: 1, w: CARD.w, h: 0 });
    place(r, home, 'c', { x: 900, y: 900, w: CARD.w, h: 0 });
    const before = cardsOn(r, c).map((x) => [x.task.id, x.placement.rect]);
    // b is drawn 200 high; the rest aren't measured and count a card's room.
    const back = arrange(r, c, (id) => (id === 'b' ? 200 : undefined));
    const at = new Map(cardsOn(r, c).map((x) => [x.task.id, x.rect]));
    // Reading order: d (y 1) reads first, but it hangs under its parent b.
    expect(at.get('b')).toMatchObject({ x: GAP, y: FRAME_HEADER });
    expect(at.get('d')).toMatchObject({ x: GAP, y: FRAME_HEADER + 200 + ARRANGE_GAP });
    expect(at.get('a')).toMatchObject({ x: GAP + CARD.w + ARRANGE_GAP, y: FRAME_HEADER });
    // The frame fits what it holds.
    const tall = 200 + ARRANGE_GAP + CARD.h;
    expect(parseRect(r.frames.get('f')!.rect)).toEqual({ x: 0, y: 0, w: 2 * CARD.w + ARRANGE_GAP + 2 * GAP, h: FRAME_HEADER + tall + GAP });
    expect(at.get('c')).toMatchObject({ x: 0, y: FRAME_HEADER + tall + GAP + 2 * ARRANGE_GAP });
    back();
    expect(cardsOn(r, c).map((x) => [x.task.id, x.placement.rect])).toEqual(before);
    expect(r.frames.get('f')!.rect).toBe('0,0,560,200');
  });

  it('arranges linked cards next to each other', () => {
    const r = replica();
    const c = canvasId('p');
    // Reading order a, b, c; c is linked to a, so it comes right after a.
    place(r, home, 'a', { x: 0, y: 0, w: CARD.w, h: 0 });
    place(r, home, 'b', { x: 300, y: 0, w: CARD.w, h: 0 });
    place(r, home, 'c', { x: 600, y: 0, w: CARD.w, h: 0 });
    r.edit('link', 'l', { from_id: 'c', to_id: 'a', kind: 'blocks' });
    arrange(r, c);
    const at = new Map(cardsOn(r, c).map((x) => [x.task.id, x.rect.x]));
    expect(at.get('a')).toBe(0);
    expect(at.get('c')).toBe(CARD.w + ARRANGE_GAP);
    expect(at.get('b')).toBe(2 * (CARD.w + ARRANGE_GAP));
  });

  it('starts a run of linked cards on a new row rather than break it across rows', () => {
    const r = replica();
    const c = canvasId('p');
    r.edit('task', 'g', { topic_id: 'p', title: 'G', status: 'todo' });
    r.edit('task', 'h', { topic_id: 'p', title: 'H', status: 'todo' });
    ['a', 'b', 'c', 'g', 'h'].forEach((id, i) => place(r, home, id, { x: i * 300, y: 0, w: CARD.w, h: 0 }));
    r.edit('link', 'l', { from_id: 'g', to_id: 'h', kind: 'blocks' });
    arrange(r, c);
    const at = new Map(cardsOn(r, c).map((x) => [x.task.id, x.rect]));
    // a, b and c fill most of the first row; g would fit there but h wouldn't, so both go down.
    expect(at.get('g')!.y).toBe(at.get('h')!.y);
    expect(at.get('g')!.y).toBeGreaterThan(at.get('a')!.y);
    expect(at.get('h')!.x - at.get('g')!.x).toBe(CARD.w + ARRANGE_GAP);
  });

  it('moves a card into a frame from the list, growing the frame when it is full, with Undo', () => {
    const r = replica();
    const c = canvasId('p');
    place(r, home, 'b', { x: 1000, y: 0, w: CARD.w, h: 0 });
    place(r, home, 'd', { x: 1000, y: 200, w: CARD.w, h: 0 });
    place(r, home, 'a', { x: GAP, y: FRAME_HEADER, w: CARD.w, h: 0 });
    // Room for one row of one card, which a holds.
    const one = { x: 0, y: 0, w: CARD.w + 2 * GAP, h: FRAME_HEADER + CARD.h + GAP };
    r.edit('frame', 'f', { canvas_id: c, name: 'Reading', rect: rectText(one) });
    const back = moveToFrame(r, c, 'b', 'f');
    const at = () => new Map(cardsOn(r, c).map((x) => [x.task.id, x.rect]));
    expect(at().get('b')).toMatchObject({ x: GAP, y: FRAME_HEADER + CARD.h + GAP });
    expect(frameOf(framesOn(r, c), at().get('b')!)?.frame.id).toBe('f');
    // Its subtask came along, and the frame grew a row to take it.
    expect(at().get('d')).toMatchObject({ x: GAP, y: FRAME_HEADER + CARD.h + GAP + 200 });
    expect(parseRect(r.frames.get('f')!.rect)!.h).toBe(FRAME_HEADER + 2 * (CARD.h + GAP));
    back();
    expect(at().get('b')).toMatchObject({ x: 1000, y: 0 });
    expect(at().get('d')).toMatchObject({ x: 1000, y: 200 });
    expect(r.frames.get('f')!.rect).toBe(rectText(one));
    // Out of every frame: to a free place clear of them all.
    moveToFrame(r, c, 'a', null);
    const a = at().get('a')!;
    expect(frameOf(framesOn(r, c), a)).toBeUndefined();
  });

  it('bounds what is on a canvas exactly, leaving the room for the bars to mica', () => {
    const r = replica();
    const c = canvasId('p');
    expect(shownBounds(r, c)).toBeNull();
    place(r, home, 'a', { x: 0, y: 0, w: CARD.w, h: 0 });
    place(r, home, 'b', { x: 500, y: 300, w: CARD.w, h: 0 });
    r.edit('frame', 'f', { canvas_id: c, name: 'F', rect: '-100,-50,200,100' });
    // b is drawn 200 high.
    expect(shownBounds(r, c, (id) => (id === 'b' ? 200 : undefined))).toEqual({ x: -100, y: -50, w: 500 + CARD.w + 100, h: 550 });
  });
});

describe('links off the canvas', () => {
  it('counts linked work that isn’t here once each, archived too, but nothing deleted', () => {
    const r = replica();
    placeHomed(r, home);
    const off = () => Object.fromEntries([...linksOff(r, cardsOn(r, 'canvas_p'))].map(([id, l]) => [id, l.map((x) => [x.other.id, x.role])]));
    addLink(r, 'a', 'b', 'relates');
    expect(off()).toEqual({});
    r.edit('task', 'f', { topic_id: 'q', title: 'Also elsewhere', status: 'todo' });
    addLink(r, 'a', 'e', 'blocks');
    r.edit('link', 'x', { from_id: 'e', to_id: 'a', kind: 'relates' });
    addLink(r, 'b', 'f', 'blocked_by');
    addLink(r, 'e', 'f', 'relates');
    expect(off()).toEqual({ a: [['e', 'blocks']], b: [['f', 'blocked_by']] });
    archiveTask(r, r.tasks.get('f')!);
    expect(off().b).toHaveLength(1);
    r.edit('task', 'f', { deleted: true });
    expect(off().b).toBeUndefined();
    // On the canvas, the line shows in its place.
    place(r, home, 'e');
    expect(off()).toEqual({});
  });
});

describe('work in several spaces', () => {
  const space = (id: string) => ({ kind: 'space', id }) as const;
  const on = (r: Replica, id: string) => cardsOn(r, canvasId(id)).map((c) => c.task.id).sort();
  const spot = (r: Replica, home: string, task: string) => cardsOn(r, canvasId(home)).find((c) => c.task.id === task)?.rect;

  function spaces() {
    const r = new Replica(new MemoryStore(), 'web-test0002');
    for (const [id, position] of [['home', 'a'], ['garden', 'b']]) r.edit('space', id!, { name: id, state: 'active', position, deleted: false });
    r.edit('topic', 'shed', { name: 'Shed', space_id: 'home', status: 'active', position: 'a' });
    r.edit('task', 'gate', { space_id: 'home', title: 'Fix the gate', status: 'todo', position: 'a' });
    r.edit('task', 'hinge', { space_id: 'home', parent_id: 'gate', title: 'Buy a hinge', status: 'todo', position: 'b' });
    r.edit('task', 'roof', { topic_id: 'shed', title: 'Patch the roof', status: 'todo', position: 'c' });
    return r;
  }
  const openAll = (r: Replica) => ['home', 'garden'].map((id) => placeHomed(r, space(id)));

  it('puts a card on each space’s canvas, where each keeps its own place', () => {
    const r = spaces();
    addSpace(r, 'task', 'gate', 'garden');
    openAll(r);
    expect(on(r, 'home')).toEqual(['gate', 'hinge']);
    expect(on(r, 'garden')).toEqual(['gate']);
    moveCards(r, 'canvas_garden', [{ id: 'gate', x: 640, y: 320 }]);
    expect(spot(r, 'garden', 'gate')).toMatchObject({ x: 640, y: 320 });
    expect(spot(r, 'home', 'gate')).toMatchObject({ x: 0, y: 0 });
  });

  it('keeps a topic’s work on the topic’s canvas, unless it was put in a space itself', () => {
    const r = spaces();
    addSpace(r, 'topic', 'shed', 'garden');
    openAll(r);
    expect(on(r, 'home')).not.toContain('roof');
    expect(on(r, 'garden')).toEqual([]);
    addSpace(r, 'task', 'roof', 'garden');
    // The topic is in Garden too, so that adds nothing; out of it, his own word counts.
    expect(placeHomed(r, space('garden'))).toEqual([]);
    removeSpace(r, 'topic', 'shed', 'garden');
    addSpace(r, 'task', 'roof', 'garden');
    expect(placeHomed(r, space('garden'))).toEqual(['roof']);
    placeHomed(r, { kind: 'topic', id: 'shed' });
    expect(on(r, 'shed')).toEqual(['roof']);
  });

  it('stands a subtask on its own where its parent isn’t', () => {
    const r = spaces();
    addSpace(r, 'task', 'hinge', 'garden');
    openAll(r);
    expect(on(r, 'garden')).toEqual(['hinge']);
    expect(spot(r, 'garden', 'hinge')).toMatchObject({ x: 0, y: 0 });
    expect(homedOn(r, space('garden')).map((t) => t.id)).toEqual(['hinge']);
    // The parent comes later, and both stay where they are from then on.
    addSpace(r, 'task', 'gate', 'garden');
    expect(placeHomed(r, space('garden'))).toEqual(['gate']);
    expect(spot(r, 'garden', 'hinge')).toMatchObject({ x: 0, y: 0 });
  });

  it('takes the card off with the space, keeps its links, and puts it back in its place', () => {
    const r = spaces();
    r.edit('task', 'seeds', { space_id: 'garden', title: 'Order seeds', status: 'todo', position: 'd' });
    addSpace(r, 'task', 'gate', 'garden');
    openAll(r);
    moveCards(r, 'canvas_garden', [{ id: 'gate', x: 640, y: 320 }]);
    addLink(r, 'gate', 'seeds', 'blocks');
    expect(linksOn(r, cardsOn(r, 'canvas_garden'))).toHaveLength(1);
    removeSpace(r, 'task', 'gate', 'garden');
    expect(on(r, 'garden')).toEqual(['seeds']);
    expect(placeHomed(r, space('garden'))).toEqual([]);
    expect(linksOf(r.links.values(), r.tasks, 'gate')).toHaveLength(1);
    expect(on(r, 'home')).toContain('gate');
    addSpace(r, 'task', 'gate', 'garden');
    expect(placeHomed(r, space('garden'))).toEqual(['gate']);
    expect(spot(r, 'garden', 'gate')).toMatchObject({ x: 640, y: 320 });
    expect(linksOn(r, cardsOn(r, 'canvas_garden'))).toHaveLength(1);
    // The main one swapped for another does the same.
    setSpaces(r, 'task', 'gate', ['garden']);
    expect(on(r, 'home')).not.toContain('gate');
  });

  it('shows one status on every canvas, whichever lane set it', () => {
    const r = spaces();
    addSpace(r, 'task', 'gate', 'garden');
    openAll(r);
    r.edit('frame', 'doing', { canvas_id: 'canvas_home', name: 'Doing', lane: 'in_progress', rect: '-40,-80,600,600', deleted: false });
    r.edit('frame', 'done', { canvas_id: 'canvas_garden', name: 'Done', lane: 'done', rect: '-40,-80,600,600', deleted: false });
    // What dropping it into a lane does; the other canvas's lane neither moves the card nor sets it back.
    const before = spot(r, 'home', 'gate');
    setStatus(r, r.tasks.get('gate')!, 'done');
    openAll(r);
    expect([...cardsOn(r, 'canvas_home'), ...cardsOn(r, 'canvas_garden')].filter((c) => c.task.id === 'gate').map((c) => c.task.status)).toEqual(['done', 'done']);
    expect(spot(r, 'home', 'gate')).toEqual(before);
  });

  it('comes off every canvas when archived or deleted, and back on each', () => {
    const r = spaces();
    addSpace(r, 'task', 'gate', 'garden');
    openAll(r);
    archiveTask(r, r.tasks.get('gate')!);
    expect([on(r, 'home').includes('gate'), on(r, 'garden').includes('gate')]).toEqual([false, false]);
    r.edit('task', 'gate', { archived_at: null, deleted: true });
    expect(on(r, 'garden')).toEqual([]);
    restore(r, r.tasks.get('gate')!);
    openAll(r);
    expect([on(r, 'home').includes('gate'), on(r, 'garden').includes('gate')]).toEqual([true, true]);
    // One space archived: the other's canvas goes on as it was.
    r.edit('space', 'home', { state: 'archived' });
    openAll(r);
    expect(on(r, 'garden')).toEqual(['gate']);
  });

  it('keeps a card placed by hand where the task went into a topic', () => {
    const r = spaces();
    openAll(r);
    setTopic(r, r.tasks.get('gate')!, 'shed');
    placeHomed(r, { kind: 'topic', id: 'shed' });
    expect(on(r, 'shed')).toEqual(['gate', 'roof']);
    // It lives in the topic now, so its old card is a guest: he can take it off, and it stays off.
    unplace(r, 'canvas_home', ['gate']);
    expect(placeHomed(r, space('home'))).toEqual([]);
    expect(on(r, 'home')).not.toContain('gate');
  });
});
