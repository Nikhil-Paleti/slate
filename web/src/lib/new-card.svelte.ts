// A new card, open as a page from the start. Nothing is made until there's
// something in it, and then it saves as he types. Words like "45m fri" in the
// title fill in its fields, and leave the title once he's done with it. It's a
// note until it has an estimate and a day, and then a task. Leaving the page
// says what was made, or drops a card with nothing in it.

import { createHabit } from './actions';
import { canvasId, placeAt, placeBeside, unplace } from './canvas';
import { reopenHome, topicClosed } from './closing';
import { scheduleText } from './habits';
import { addLink, linkId, linksOf } from './links';
import { quoted } from './names';
import { labelColor, parseQuickAdd, tokenMarks, type Parsed } from './quickadd';
import { sameValue, uuidv7 } from './replica.svelte';
import type { Screen } from './screen.svelte';
import { newShortId } from './short-id';
import { blank, isNote, type Space, type Task, type TaskStatus, type Topic } from './types';
import type { AddTo } from './ui.svelte';
import { oneLine, visible } from './view';

/** How long he stops typing before the title is saved. */
const PAUSE_MS = 400;

/** What the words in a title can set. */
type Fields = Pick<Task, 'topic_id' | 'space_id' | 'estimate' | 'do_on' | 'do_until' | 'do_at' | 'due' | 'priority' | 'labels' | 'status'>;

function fieldsOf(t: Task): Fields {
  const { topic_id, space_id, estimate, do_on, do_until, do_at, due, priority, labels, status } = t;
  return { topic_id, space_id, estimate, do_on, do_until, do_at, due, priority, labels, status };
}

export class NewCard {
  /** What shows until the card is made. */
  readonly #blank: Task;
  /** The title with its "45m fri" still in it, while he's typing it. */
  #typed = $state<string | null>(null);
  /** The card's fields before that typing: what they go back to when a word goes. */
  #before: Fields | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #left = false;

  constructor(
    readonly screen: Screen,
    readonly from: AddTo | null = null,
    readonly id = uuidv7(),
  ) {
    const { ui, topic, space } = screen;
    const inTopic = topic && !topic.deleted ? topic.id : null;
    const start = from?.status;
    this.#blank = {
      ...blank('task', this.id),
      // It goes where he is: in the topic, or right in the space, whose page shows.
      topic_id: inTopic,
      space_id: !inTopic && ui.page === 'space' && space ? space.id : null,
      priority: from?.priority ?? 0,
      // Work that's over needs no plan, so it's a task from the start.
      status: start === 'done' || start === 'canceled' ? start : null,
    };
  }

  /** Its page opens, with `text` in the title. */
  open(text = ''): void {
    this.#replica.hold(this.id, () => this.#make());
    if (text) this.type(text);
  }

  get #replica() {
    return this.screen.session.replica;
  }

  /** The card itself, or an empty one until it's made. */
  get task(): Task {
    return this.#replica.tasks.get(this.id) ?? this.#blank;
  }

  get made(): boolean {
    return this.#replica.tasks.has(this.id);
  }

  /** The canvas card it goes beside, linked. */
  readonly beside = $derived.by<Task | null>(() => {
    const t = this.from?.beside ? this.#replica.tasks.get(this.from.beside.id) : undefined;
    return t && !t.deleted ? t : null;
  });

  /** The title as its box shows it. */
  get title(): string {
    return this.#typed ?? this.task.title;
  }

  /** What the title says. An @name means an open topic or space if one goes by it, else a closed one. */
  readonly parsed = $derived.by<Parsed>(() => {
    const r = this.#replica;
    const labels = [...r.labels.values()].filter((l) => !l.deleted);
    const read = (topics: Topic[], spaces: Space[]) =>
      parseQuickAdd(this.#typed ?? '', { labels, topics, spaces, today: this.screen.now });
    const topics = visible(r.topics.values());
    const { spaces } = this.screen;
    const open = read(
      topics.filter((p) => !topicClosed(p, r)),
      spaces.filter((a) => a.state !== 'archived'),
    );
    return open.topic || open.space ? open : read(topics, spaces);
  });

  /** The words it understood, for the title to color. */
  readonly marks = $derived(tokenMarks(this.#typed ?? '', this.parsed.tokens));

  /** What it will be: a repeat in the title makes a habit. */
  readonly kind = $derived<'habit' | 'note' | 'task'>(this.parsed.repeat ? 'habit' : isNote(this.task) ? 'note' : 'task');

  /** One line on what it is so far, and what it takes to be a task. */
  readonly hint = $derived.by<string>(() => {
    const { parsed, task } = this;
    const r = this.#replica;
    if (parsed.repeat) return `It repeats, so it’s a habit: ${scheduleText({ schedule: parsed.repeat, target: 1 })}.`;
    const topic = this.screen.topicOf(task);
    const space = !topic && task.space_id ? r.spaces.get(task.space_id) : undefined;
    const closed = topic && topicClosed(topic, r) ? topic.name : space?.state === 'archived' ? space.name : null;
    if (closed) return this.kind === 'note' ? `${closed} is closed, and stays closed for a note.` : `${closed} is closed: this reopens it.`;
    if (this.kind === 'task') return '';
    if (task.estimate) return 'This card is a note. Pick a day too, and it’s a task.';
    if (task.do_on) return 'This card is a note. Add an estimate too, and it’s a task.';
    return 'This card is a note. With an estimate and a day, it’s a task. Try typing 45m fri in the title.';
  });

  /** Takes what's in the title's box, and saves it once he pauses. */
  type(text: string): void {
    if (this.#left) return;
    this.#before ??= fieldsOf(this.task);
    this.#typed = oneLine(text);
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#save(false), PAUSE_MS);
  }

  /** He's done with the title: it keeps its own words, and the rest are in the fields. A habit's stay until it's made. */
  settle(): void {
    if (this.#typed === null || this.#left) return;
    this.#save(true);
    if (this.parsed.repeat) return;
    this.#typed = null;
    this.#before = null;
  }

  /** After an estimate or a day is picked: with both, a note is a task. */
  planned(): void {
    const t = this.task;
    if (isNote(t) && t.estimate && t.do_on) this.#replica.edit('task', this.id, { status: this.#open });
  }

  /** The status a task starts with: the board column's it was added in, or Todo. */
  get #open(): TaskStatus {
    return this.from?.status ?? 'todo';
  }

  /** Writes the title and what its words say. `done` makes labels it names that don't exist: "#er" may still be on its way to "#errand". */
  #save(done: boolean): void {
    clearTimeout(this.#timer);
    const [typed, was] = [this.#typed, this.#before];
    if (typed === null || !was || (!typed.trim() && !this.made)) return;
    const p = this.parsed;
    const r = this.#replica;
    // A habit is made on leaving. Until then the card keeps the whole line.
    if (p.repeat) return this.#edit({ ...was, title: typed.trim() });
    const labels = [...was.labels, ...p.labels.map((l) => l.id)];
    if (done) for (const name of p.newLabels) labels.push(r.create('label', { name, color: labelColor(name) }));
    const estimate = p.estimate ?? was.estimate;
    // A time alone means today, unless the card has a day already.
    const says = p.tokens.some((t) => t.kind === 'day');
    const do_on = says ? p.doOn : (was.do_on ?? p.doOn);
    this.#edit({
      title: p.title,
      topic_id: p.topic ? p.topic.id : p.space ? null : was.topic_id,
      space_id: p.space ? p.space.id : p.topic ? null : was.space_id,
      estimate,
      do_on,
      do_until: says ? p.doUntil : was.do_until,
      do_at: p.doAt ?? was.do_at,
      due: p.due ?? was.due,
      priority: p.priority ?? was.priority,
      labels: [...new Set(labels)],
      status: was.status ?? (estimate && do_on ? this.#open : null),
    });
  }

  /** Changes only the fields that differ. */
  #edit(fields: Partial<Task>): void {
    const now = this.task;
    const changed = Object.entries(fields).filter(([k, v]) => !sameValue(now[k as keyof Task], v));
    if (changed.length) this.#replica.edit('task', this.id, Object.fromEntries(changed));
  }

  /** Makes the card where it was started. One from a canvas card goes beside it, linked. */
  #make(): void {
    const r = this.#replica;
    r.edit('task', this.id, { short_id: newShortId(), ...fieldsOf(this.#blank) });
    const at = this.from?.beside;
    if (!at || !this.beside) return;
    if (at.at) placeAt(r, at.home, this.id, at.at);
    else placeBeside(r, at.home, at.id, this.id);
    addLink(r, at.id, this.id, 'relates');
  }

  /** Takes it back, with its place on the canvas and its link there. */
  #unmake(): void {
    const r = this.#replica;
    if (!this.made) return;
    r.edit('task', this.id, { deleted: true });
    const at = this.from?.beside;
    if (!at) return;
    unplace(r, canvasId(at.home.id), [this.id]);
    const link = linkId(at.id, this.id, 'relates');
    if (r.links.get(link)?.deleted === false) r.edit('link', link, { deleted: true });
  }

  /** Whether nothing was written in it. Fields alone, like a day, are nothing to keep. */
  #empty(t: Task): boolean {
    const r = this.#replica;
    return (
      !t.title.trim() &&
      !t.description.trim() &&
      !this.screen.checklistOf(t).length &&
      linksOf(r.links.values(), r.tasks, t.id).every((l) => l.other.id === this.from?.beside?.id)
    );
  }

  /** The page is left: says what was made, with Undo, or drops an empty card. */
  leave(): void {
    if (this.#left) return;
    const { screen } = this;
    const { ui } = screen;
    const r = this.#replica;
    if (this.parsed.repeat && this.parsed.title) {
      clearTimeout(this.#timer);
      this.#left = true;
      return this.#makeHabit(this.parsed);
    }
    this.settle();
    this.#left = true;
    r.dropHeld(this.id);
    const t = r.tasks.get(this.id);
    if (!t || t.deleted) return;
    if (this.#empty(t)) return this.#unmake();
    // Archived from its own page, which said so.
    if (t.archived_at != null) return;
    const opened = reopenHome(r, t);
    // One the filters leave out would seem to have gone nowhere, so it says so.
    const hidden = screen.hides(t.id);
    if (!hidden && ui.open === null) ui.selected = t.id;
    const also = opened.names.length ? ` and reopened ${opened.names.join(' and ')}` : '';
    ui.say(
      `${isNote(t) ? 'Saved as a note:' : 'Added'} ${quoted(t)}${also}${hidden ? '. The filters on this page hide it.' : ''}`,
      () => {
        this.#unmake();
        opened.undo();
      },
    );
  }

  /** Makes the habit the title describes, starting today, in place of the card. */
  #makeHabit(p: Parsed): void {
    const r = this.#replica;
    r.dropHeld(this.id);
    const notes = this.task.description;
    const undo = r.withUndo(() => {
      this.#unmake();
      const id = createHabit(r, p.title, p.repeat!, 1, this.screen.day, [...r.habits.values()]);
      if (id && notes) r.edit('habit', id, { notes });
    });
    this.screen.ui.say(`Added habit “${p.title}”`, undo);
  }
}

/** Opens a new card over the page, with `text` in its title. From another new card, it takes that one's place. */
export function openNewCard(screen: Screen, text = '', from: AddTo | null = null): void {
  const { ui } = screen;
  const card = new NewCard(screen, from);
  ui.move('in', card.id, () => {
    const last = screen.newCard;
    last?.leave();
    card.open(text);
    screen.newCard = card;
    ui.show(card.id, last !== null && ui.open === last.id);
  });
}
