// The made-up data in the pictures. Days are written out, so it looks the
// same on every run: NOW is a Wednesday, and slate's clock starts there.
export const NOW = '2026-05-13 10:00:00';

// Opening a space shows the whole app in its color; gray means none.
const spaces = [
  { id: 'home', name: 'Home', why: 'A calm place to come back to', color: 'gray', icon: 'home', state: 'active' },
  { id: 'garden', name: 'Garden', why: 'Grow something we can eat', color: 'green', icon: 'target', state: 'active' },
  { id: 'music', name: 'Music', why: 'Play with friends by summer', color: 'purple', icon: 'target', state: 'active' },
  { id: 'sailing', name: 'Sailing', why: 'Learn to sail alone', color: 'blue', icon: 'compass', state: 'someday' },
];

const topics = [
  { id: 'shed', name: 'Build a tool shed', spaces: ['home', 'garden'], description: 'A small shed behind the house, for the bikes and the garden tools.' },
  { id: 'hall', name: 'Paint the hallway', spaces: ['home'], description: 'Two coats, warm white.' },
  { id: 'beds', name: 'Raised beds', spaces: ['garden'] },
  { id: 'songs', name: 'Ten songs by heart', spaces: ['music'], description: 'One a month.' },
];

const labels = [
  { id: 'errand', name: 'errand', color: '#e8813a' },
  { id: 'idea', name: 'idea', color: '#8b5cf6' },
];

const tasks = [
  { id: 'gate', title: 'Rehang the garden gate', spaces: ['home', 'garden'], status: 'in_progress', priority: 1, due: '2026-05-15', do_on: '2026-05-13', do_at: '10:30', estimate: 90, labels: ['errand'], description: 'It drags on the left side. The hinge is **bent**.\n\n- Lift it off\n- Straighten the post' },
  { id: 'hinge', title: 'Buy a new hinge', parent_id: 'gate', status: 'todo', do_on: '2026-05-14', estimate: 30 },
  { id: 'plan', title: 'Draw the shed to scale', topic_id: 'shed', status: 'in_progress', priority: 2, due: '2026-05-13', do_on: '2026-05-13', do_at: '14:00', estimate: 60 },
  { id: 'wood', title: 'Order the timber', topic_id: 'shed', status: 'todo', priority: 1, due: '2026-05-16', estimate: 45 },
  { id: 'base', title: 'Lay the base', topic_id: 'shed', status: 'backlog' },
  { id: 'permit', title: 'Ask about the permit', topic_id: 'shed', status: 'done' },
  { id: 'roof', title: 'Roofing choices', topic_id: 'shed', status: null, description: 'Felt is cheap, metal lasts.\n\n- Felt: 10 years\n- Metal: 40 years' },
  { id: 'paint', title: 'Buy two tins of warm white', topic_id: 'hall', status: 'todo', priority: 2, due: '2026-05-14', estimate: 30, labels: ['errand'] },
  { id: 'tape', title: 'Tape the edges', topic_id: 'hall', status: 'todo', priority: 3, do_on: '2026-05-14', do_at: '17:00', estimate: 45 },
  { id: 'sand', title: 'Sand the old paint', topic_id: 'hall', status: 'done' },
  { id: 'soil', title: 'Bring in the soil', topic_id: 'beds', status: 'todo', due: '2026-05-19', do_on: '2026-05-16', do_at: '09:00', estimate: 120 },
  { id: 'chords', title: 'Learn the bridge of song four', topic_id: 'songs', status: 'todo', do_on: '2026-05-13', estimate: 45 },
  { id: 'tap', title: 'Fix the dripping tap', spaces: ['home'], status: 'todo', priority: 2, due: '2026-05-12', do_on: '2026-05-12', estimate: 30 },
  { id: 'light', title: 'Find a warmer bulb for the hall', spaces: ['home'], status: 'backlog', labels: ['idea'] },
  { id: 'water', title: 'Set up drip watering', spaces: ['garden'], status: 'todo', priority: 3, estimate: 60 },
  { id: 'frost', title: 'Frost dates', spaces: ['garden'], status: null, description: 'Last frost is usually in the middle of April.' },
  { id: 'papers', title: 'Renew the car papers', status: 'todo', priority: 2, due: '2026-05-18', estimate: 20 },
];

const links = [
  { from: 'wood', to: 'gate', kind: 'blocks' },
  { from: 'plan', to: 'wood', kind: 'relates' },
  { from: 'plan', to: 'roof', kind: 'relates' },
];

const habits = [
  { id: 'scales', name: 'Practice scales', space_id: 'music', schedule: { every: 'day' } },
  { id: 'pots', name: 'Water the pots', space_id: 'garden', schedule: { per_week: 3 } },
];
const ticks = { scales: ['05-04', '05-05', '05-07', '05-08', '05-09', '05-10', '05-11', '05-12'], pots: ['05-04', '05-06', '05-09', '05-11'] };

const tracked = [
  ['plan', '2026-05-11T16:00Z', '2026-05-11T18:00Z'],
  ['tap', '2026-05-12T09:00Z', '2026-05-12T09:30Z'],
  ['chords', '2026-05-12T19:00Z', '2026-05-12T20:00Z'],
];

/** Fills an empty slate at `url` through its API. */
export async function seed(url) {
  const send = async (method, path, body) => {
    const r = await fetch(`${url}/api/v2${path}`, { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    if (!r.ok) throw new Error(`${method} ${path} ${JSON.stringify(body)}: ${await r.text()}`);
    return r.json().catch(() => null);
  };
  const post = (path, body) => send('POST', path, body);
  const needsPlan = (t) => t.status && t.status !== 'done' && !t.parent_id && !(t.estimate && t.do_on);
  async function unplan(t) {
    const { now } = await post('/sync/push', { client_id: 'seed', changes: [] });
    const hlc = `${String(now + 1000).padStart(16, '0')}-00000-seed`;
    const changes = ['estimate', 'do_on'].filter((f) => !t[f]).map((field) => ({ entity: 'task', id: t.id, field, value: null, hlc }));
    const { results } = await post('/sync/push', { client_id: 'seed', changes });
    if (results.some((r) => r.result !== 'accepted')) throw new Error(`${t.id}: ${JSON.stringify(results)}`);
  }

  for (const s of spaces) await post('/spaces', s);
  for (const t of topics) await post('/topics', { status: 'active', ...t });
  for (const l of labels) await post('/labels', l);
  for (const t of tasks) {
    // One from before days and estimates were asked for: made planned, and
    // then what it didn't have is taken away, as an old device could.
    await post('/tasks', { ...t, ...(needsPlan(t) && { estimate: t.estimate ?? 15, do_on: t.do_on ?? '2026-05-13' }) });
    if (needsPlan(t)) await unplan(t);
  }
  for (const text of ['Unscrew the old hinge', 'Check the post is straight', 'Oil the latch']) await post('/tasks/gate/checklist', { text });
  for (const l of links) await post('/links', l);
  for (const h of habits) {
    await post('/habits', h);
    for (const day of ticks[h.id]) await send('PUT', `/habits/${h.id}/checkins/2026-${day}`, { count: 1 });
  }
  for (const [id, from, to] of tracked) await post(`/tasks/${id}/time`, { started_at: Date.parse(from), ended_at: Date.parse(to) });
}
