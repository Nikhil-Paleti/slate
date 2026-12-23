// The made-up data in the pictures. Days are written out, so it looks the
// same on every run: NOW is a Wednesday, and slate's clock starts there.
export const NOW = '2026-05-13 10:00:00';

// Opening an area shows the whole app in its color; gray means none.
const areas = [
  { id: 'home', name: 'Home', why: 'A calm place to come back to', color: 'gray', icon: 'home', state: 'active', budget: { p: 180 } },
  { id: 'garden', name: 'Garden', why: 'Grow something we can eat', color: 'green', icon: 'target', state: 'active', budget: { p: 120 } },
  { id: 'music', name: 'Music', why: 'Play with friends by summer', color: 'purple', icon: 'target', state: 'active' },
  { id: 'sailing', name: 'Sailing', why: 'Learn to sail alone', color: 'blue', icon: 'compass', state: 'someday' },
];

const topics = [
  { id: 'shed', name: 'Build a tool shed', areas: ['home', 'garden'], description: 'A small shed behind the house, for the bikes and the garden tools.' },
  { id: 'hall', name: 'Paint the hallway', areas: ['home'], description: 'Two coats, warm white.' },
  { id: 'beds', name: 'Raised beds', areas: ['garden'] },
  { id: 'songs', name: 'Ten songs by heart', areas: ['music'], description: 'One a month.' },
];

const labels = [
  { id: 'errand', name: 'errand', color: '#e8813a' },
  { id: 'idea', name: 'idea', color: '#8b5cf6' },
];

const tasks = [
  { id: 'gate', title: 'Rehang the garden gate', areas: ['home', 'garden'], status: 'in_progress', priority: 1, due: '2026-05-15', do_on: '2026-05-13', do_at: '10:30', estimate: 90, labels: ['errand'], description: 'It drags on the left side. The hinge is **bent**.\n\n- Lift it off\n- Straighten the post' },
  { id: 'hinge', title: 'Buy a new hinge', parent_id: 'gate', status: 'todo', estimate: 30 },
  { id: 'plan', title: 'Draw the shed to scale', project_id: 'shed', status: 'in_progress', priority: 2, due: '2026-05-13', do_on: '2026-05-13', do_at: '14:00', estimate: 60 },
  { id: 'wood', title: 'Order the timber', project_id: 'shed', status: 'todo', priority: 1, due: '2026-05-16', estimate: 45 },
  { id: 'base', title: 'Lay the base', project_id: 'shed', status: 'backlog' },
  { id: 'permit', title: 'Ask about the permit', project_id: 'shed', status: 'done' },
  { id: 'roof', title: 'Roofing choices', project_id: 'shed', kind: 'note', description: 'Felt is cheap, metal lasts.\n\n- Felt: 10 years\n- Metal: 40 years' },
  { id: 'paint', title: 'Buy two tins of warm white', project_id: 'hall', status: 'todo', priority: 2, due: '2026-05-14', estimate: 30, labels: ['errand'] },
  { id: 'tape', title: 'Tape the edges', project_id: 'hall', status: 'todo', priority: 3, do_on: '2026-05-14', do_at: '17:00', estimate: 45 },
  { id: 'sand', title: 'Sand the old paint', project_id: 'hall', status: 'done' },
  { id: 'soil', title: 'Bring in the soil', project_id: 'beds', status: 'todo', due: '2026-05-19', do_on: '2026-05-16', do_at: '09:00', estimate: 120 },
  { id: 'chords', title: 'Learn the bridge of song four', project_id: 'songs', status: 'todo', do_on: '2026-05-13', estimate: 45 },
  { id: 'tap', title: 'Fix the dripping tap', areas: ['home'], status: 'todo', priority: 2, due: '2026-05-12', estimate: 30 },
  { id: 'light', title: 'Find a warmer bulb for the hall', areas: ['home'], status: 'backlog', labels: ['idea'] },
  { id: 'water', title: 'Set up drip watering', areas: ['garden'], status: 'todo', priority: 3, estimate: 60 },
  { id: 'frost', title: 'Frost dates', areas: ['garden'], kind: 'note', description: 'Last frost is usually in the middle of April.' },
  { id: 'papers', title: 'Renew the car papers', status: 'todo', priority: 2, due: '2026-05-18', estimate: 20 },
];

const links = [
  { from: 'wood', to: 'gate', kind: 'blocks' },
  { from: 'plan', to: 'wood', kind: 'relates' },
  { from: 'plan', to: 'roof', kind: 'relates' },
];

const habits = [
  { id: 'scales', name: 'Practice scales', interest_id: 'music', schedule: { every: 'day' } },
  { id: 'pots', name: 'Water the pots', interest_id: 'garden', schedule: { per_week: 3 } },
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
    const r = await fetch(url + path, { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    if (!r.ok) throw new Error(`${method} ${path} ${JSON.stringify(body)}: ${await r.text()}`);
  };
  const post = (path, body) => send('POST', path, body);

  await post('/api/spaces', { id: 'p', name: 'Personal', key: 'PER', weekly_min: 900 });
  for (const a of areas) await post('/api/interests', a);
  for (const t of topics) await post('/api/projects', { space_id: 'p', status: 'active', ...t });
  for (const l of labels) await post('/api/labels', { space_id: 'p', ...l });
  for (const t of tasks) await post('/api/tasks', { space_id: 'p', ...t });
  for (const text of ['Unscrew the old hinge', 'Check the post is straight', 'Oil the latch']) await post('/api/tasks/gate/checklist', { text });
  for (const l of links) await post('/api/links', l);
  for (const h of habits) {
    await post('/api/habits', { space_id: 'p', ...h });
    for (const day of ticks[h.id]) await send('PUT', `/api/habits/${h.id}/checkins/2026-${day}`, { count: 1 });
  }
  for (const [id, from, to] of tracked) await post(`/api/tasks/${id}/time`, { started_at: Date.parse(from), ended_at: Date.parse(to) });
}
