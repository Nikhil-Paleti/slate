import { describe, expect, it } from 'vitest';
import { Ui } from './ui.svelte';

describe('Ui.create', () => {
  it('asks for a new topic over the page showing, in the space it shows', () => {
    const ui = new Ui(null);
    ui.create('topic');
    expect([ui.page, ui.ask]).toEqual(['tasks', { kind: 'new-topic', space: null }]);
    ui.showSpace('home');
    ui.create('topic');
    expect([ui.page, ui.ask]).toEqual(['space', { kind: 'new-topic', space: 'home' }]);
  });

  it('opens the habits page and asks it for a new habit', () => {
    const ui = new Ui(null);
    ui.create('habit');
    expect(ui.page).toBe('habits');
    expect(ui.creating).toBe('habit');
  });
});

describe('Ui.say', () => {
  it('shows a mica toast, with Undo for eight seconds when it can be undone', async () => {
    const { toasts, dismiss } = await import('mica');
    const ui = new Ui(null);
    let undone = false;
    ui.say('Deleted WRK-41', () => (undone = true));
    const shown = toasts.at(-1)!;
    expect([shown.text, shown.duration, shown.action?.label]).toEqual(['Deleted WRK-41', 8000, 'Undo']);
    shown.action!.run();
    expect(undone).toBe(true);
    dismiss(shown.id);
  });
});

describe('the view a topic or a space opens in', () => {
  function stored() {
    const store = new Map<string, string>();
    return { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
  }
  const opens = (topic: 'list' | 'board' | 'canvas', space: 'tasks' | 'canvas') => () => ({ topic, space });

  it('opens topics on the default and remembers a switch for that topic alone', () => {
    const storage = stored();
    const ui = new Ui(storage);
    expect(ui.layout).toBe('list');
    ui.showTopic('p');
    expect(ui.layout).toBe('canvas');
    ui.layout = 'board';
    ui.save();
    ui.showTopic('q');
    expect(ui.layout).toBe('canvas');
    ui.showInbox();
    expect(ui.layout).toBe('list');

    const again = new Ui(storage);
    again.opensIn = opens('list', 'canvas');
    again.showTopic('q');
    expect(again.layout).toBe('list');
    again.showTopic('p');
    expect(again.layout).toBe('board');
    // Back on the default, it follows the default from then on.
    again.layout = 'list';
    again.opensIn = opens('canvas', 'canvas');
    expect(again.layout).toBe('canvas');
  });

  it('does the same for spaces, and opens none on its notes', () => {
    const storage = stored();
    const ui = new Ui(storage);
    ui.showSpace('home');
    expect(ui.pageTab).toBe('canvas');
    ui.pageTab = 'tasks';
    ui.pageTab = 'notes';
    ui.showSpace('garden');
    expect(ui.pageTab).toBe('canvas');
    ui.showSpace('home');
    expect(ui.pageTab).toBe('tasks');
    // A reload stays on the space, in its view.
    const again = new Ui(storage);
    expect([again.space, again.pageTab]).toEqual(['home', 'tasks']);
    again.opensIn = opens('canvas', 'tasks');
    again.showSpace('garden');
    expect(again.pageTab).toBe('tasks');
    // A topic's tasks and notes are apart from it.
    again.showTopic('p');
    expect(again.pageTab).toBe('tasks');
  });

  it('reads only views it has', () => {
    const storage = stored();
    storage.setItem('slate.ui', JSON.stringify({ page: 'tasks', topic: 'p', topicLayout: 'board', topicViews: { p: 'timeline', q: 'list' }, spaceViews: 3 }));
    const ui = new Ui(storage);
    expect(ui.layout).toBe('canvas');
    ui.showTopic('q');
    expect(ui.layout).toBe('list');
  });
});

describe('filters', () => {
  it('stay on the page they were put on, over a reload, until cleared', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    const ui = new Ui(storage);
    ui.setFilters('home', { status: ['todo'] });
    ui.setFilters('garden', { due: ['late'] });
    const again = new Ui(storage);
    expect([again.filtersOn('home'), again.filtersOn('garden'), again.filtersOn('music')]).toEqual([{ status: ['todo'] }, { due: ['late'] }, {}]);
    again.setFilters('home', {});
    expect(JSON.parse(store.get('slate.ui')!).filters).toEqual({ garden: { due: ['late'] } });
  });

  it('reads only filters it has', () => {
    const saved = JSON.stringify({ filters: { home: { color: ['red'] }, garden: { label: ['errand'], due: 3 }, music: 'late' } });
    const ui = new Ui({ getItem: () => saved, setItem: () => {} });
    expect([ui.filtersOn('home'), ui.filtersOn('garden'), ui.filtersOn('music')]).toEqual([{}, { label: ['errand'] }, {}]);
  });
});

describe('Ui.open', () => {
  it('goes back through the tasks it was opened from, then closes', () => {
    const ui = new Ui(null);
    ui.open = 'parent';
    ui.open = 'child';
    ui.open = 'linked';
    ui.back();
    expect(ui.open).toBe('child');
    ui.back();
    expect(ui.open).toBe('parent');
    ui.back();
    expect(ui.open).toBeNull();
  });

  it('steps to a neighbour without adding to the way back', () => {
    const ui = new Ui(null);
    ui.open = 'a';
    ui.step('b');
    expect([ui.open, ui.selected, ui.depth]).toEqual(['b', 'b', 1]);
    ui.back();
    expect(ui.open).toBeNull();
  });

  it('goes back several tasks at once, with what closed it', () => {
    const ui = new Ui(null);
    ui.open = 'a';
    ui.open = 'b';
    ui.open = 'c';
    const moves: string[] = [];
    ui.move = (how, task, change) => (moves.push(`${how} ${task}`), change());
    let gone = false;
    ui.back(() => (gone = true), 2);
    expect([ui.open, ui.depth, gone]).toEqual(['a', 1, true]);
    ui.step('b', -1);
    ui.show(null);
    expect(moves).toEqual(['out c', 'previous b']);
  });

  it('forgets the way back once closed', () => {
    const ui = new Ui(null);
    ui.open = 'parent';
    ui.open = 'child';
    ui.open = null;
    ui.open = 'other';
    ui.back();
    expect(ui.open).toBeNull();
  });

  it('closes on the way to any page only while it covers the page', () => {
    const ui = new Ui(null);
    ui.open = 'a';
    ui.showToday();
    expect(ui.open).toBe('a');
    ui.covered = true;
    ui.showToday();
    expect(ui.open).toBeNull();
  });
});

describe('Ui on reopening', () => {
  it('keeps a topic only on the tasks page', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    store.set('slate.ui', JSON.stringify({ page: 'calendar', topic: 'p' }));
    expect(new Ui(storage).topic).toBeNull();
    store.set('slate.ui', JSON.stringify({ page: 'tasks', topic: 'p' }));
    expect(new Ui(storage).topic).toBe('p');
  });

  it('reads what was saved when areas were interests and topics projects', () => {
    let kept: object = {};
    const storage = { getItem: () => JSON.stringify(kept), setItem: () => {} };
    const old = { project: null, interest: null, groupBy: 'priority', subtasks: 'separate', unfolded: ['garden'] };
    kept = {
      ...old,
      page: 'interest',
      interest: 'garden',
      areaViews: { garden: 'board' },
      areaGroupBy: 'due',
      settings: 'areas',
      filters: { inbox: { area: ['garden'], status: ['todo'] } },
    };
    const ui = new Ui(storage);
    expect([ui.page, ui.space, ui.pageTab, ui.settings]).toEqual(['space', 'garden', 'board', 'spaces']);
    expect([ui.groupBy, ui.spaceGroupBy, ui.subtasks, ui.unfolded]).toEqual(['priority', 'due', 'separate', ['garden']]);
    expect(ui.filtersOn('inbox')).toEqual({ space: ['garden'], status: ['todo'] });
    kept = { ...old, page: 'tasks', project: 'shed', topicViews: { shed: 'list' } };
    const topic = new Ui(storage);
    expect([topic.topic, topic.layout]).toEqual(['shed', 'list']);
    for (const page of ['interests', 'projects']) {
      kept = { ...old, page };
      expect(new Ui(storage).page).toBe('spaces');
    }
  });
});

describe('Ui.settings', () => {
  it('is still open on its section after a reload, over the page it was opened from', () => {
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    const ui = new Ui(storage);
    ui.showCalendar();
    ui.settings = 'day';
    const again = new Ui(storage);
    expect([again.settings, again.page]).toEqual(['day', 'calendar']);
    again.settings = null;
    expect(new Ui(storage).settings).toBeNull();
  });

  it('opens tasks where the old page of spaces was saved', () => {
    const storage = { getItem: () => JSON.stringify({ page: 'spaces' }), setItem: () => {} };
    expect(new Ui(storage).page).toBe('tasks');
  });
});
