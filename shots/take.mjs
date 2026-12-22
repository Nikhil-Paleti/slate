// Fills a fresh slate with made-up data and pictures its screens in Chrome.
import { execFileSync, spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { setTimeout as sleep } from 'node:timers/promises';
const { chromium } = createRequire('/tmp/driver/')('playwright-core');

const B = 'http://127.0.0.1:7879';
const DB = '/tmp/shots.db';
const OUT = 'out';
const only = process.env.ONLY?.split(',');
mkdirSync(OUT, { recursive: true });
const report = [];
const say = (line) => (report.push(line), console.log(line));

let server;
async function start() {
  server = spawn('built/slate', { env: { ...process.env, SLATE_DEV: 'sam', SLATE_DB: DB, SLATE_ADDR: '127.0.0.1:7879' }, stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    try { if ((await fetch(B + '/api/spaces')).ok) return; } catch {}
    await sleep(100);
  }
  throw new Error('slate did not start');
}
const stop = () => new Promise((done) => (server.once('exit', done), server.kill()));
const files = ['', '-wal', '-shm'];
async function reset() {
  await stop();
  for (const f of files) {
    rmSync(DB + f, { force: true });
    if (existsSync(`${DB}.seeded${f}`)) copyFileSync(`${DB}.seeded${f}`, DB + f);
  }
  await start();
}
const api = async (path, method = 'GET', body) => {
  const r = await fetch(B + path, { method, headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body) });
  return r.ok ? r.json().catch(() => null) : Promise.reject(new Error(`${method} ${path}: ${r.status} ${await r.text()}`));
};

for (const f of files) rmSync(DB + f, { force: true });
await start();
execFileSync('python3', ['shots/seed.py', B], { stdio: 'inherit' });
await stop();
for (const f of files) if (existsSync(DB + f)) copyFileSync(DB + f, `${DB}.seeded${f}`);
await start();

const browser = await chromium.launch({ channel: 'chrome', ignoreDefaultArgs: ['--hide-scrollbars'] });
const LISTS = { topicViews: Object.fromEntries(['hall', 'shed', 'beds', 'fence', 'tricks'].map((id) => [id, 'list'])), areaViews: { home: 'tasks', garden: 'tasks', skate: 'tasks' } };

/** A new browser on a page: `at` is what the app would have saved. */
async function open({ dark = false, phone = false, at = {}, lists = true, height } = {}) {
  const context = await browser.newContext({
    viewport: phone ? { width: 390, height: 844 } : { width: 1440, height: height ?? 900 },
    deviceScaleFactor: phone ? 2 : 1,
    isMobile: phone,
    hasTouch: phone,
    colorScheme: dark ? 'dark' : 'light',
    timezoneId: 'America/Los_Angeles',
    locale: 'en-US',
  });
  const ui = { space: 'p', view: 'inbox', page: 'tasks', layout: 'list', ...(lists ? LISTS : {}), ...at };
  await context.addInitScript((ui) => {
    if (!sessionStorage.getItem('set')) localStorage.setItem('slate.ui', JSON.stringify(ui)), sessionStorage.setItem('set', '1');
  }, ui);
  const page = await context.newPage();
  page.setDefaultTimeout(6000);
  page.on('pageerror', (e) => say(`  PAGE ERROR ${e.message}`));
  page.on('console', (m) => m.type() === 'error' && say(`  console: ${m.text().slice(0, 200)}`));
  await page.goto(B);
  await page.getByText(phone ? 'Areas' : 'Inbox').first().waitFor();
  await page.evaluate(() => document.fonts.ready);
  await sleep(900);
  return page;
}
const settle = (ms = 450) => sleep(ms);
async function shot(page, name) {
  await settle();
  await page.screenshot({ path: `${OUT}/${name}.png` });
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  if (wide > 0) say(`  ${name}: page is ${wide}px too wide`);
}
const check = (what, ok, more = '') => say(`  ${ok ? 'PASS' : 'FAIL'} ${what}${more ? ` (${more})` : ''}`);
const button = (page, name, exact = true) => page.getByRole('button', { name, exact });
const segment = (page, group, name) => page.getByRole('radiogroup', { name: group, exact: true }).getByRole('radio', { name });
const undo = async (page) => { await button(page, 'Undo').last().click(); await settle(700); };
const seen = (loc) => loc.first().isVisible();
const topic = (id) => api(`/api/projects/${id}`);
const inside = async (page, loc) => {
  const b = await loc.first().boundingBox();
  return !!b && b.x >= 0 && b.x + b.width <= page.viewportSize().width;
};
/** On a phone everything starts at the Areas tab. */
async function areasTab(page) { await page.getByRole('navigation', { name: 'Tabs' }).or(page.getByLabel('Tabs')).first().getByText('Areas').click(); await settle(); }
const area = (id) => ({ page: 'interest', interest: id });
const inTopic = (id) => ({ page: 'tasks', project: id });
const unfold = async (page, title) => { await page.locator('.mica-list-group-toggle', { hasText: title }).last().click(); await settle(); };

/** A task's title. The middle of its row can be the Archive button that shows on hover. */
const row = (page, title) => page.locator('main [data-task]').getByText(title, { exact: true }).first();

const looks = { light: {}, dark: { dark: true }, phone: { phone: true }, 'phone-dark': { phone: true, dark: true } };
const scenes = [];
/** One scene, in each of its looks, on fresh data each time. */
const scene = (name, which, run) => scenes.push({ name, which, run });
const CLOSED = 'Closed';

scene('01-garden-notes', ['light', 'dark', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: area('garden') });
  if (look.phone) { await areasTab(page); await page.locator('main').getByText('Garden', { exact: true }).first().click(); await settle(); }
  await segment(page, 'Show', 'Notes').click();
  await settle();
  await unfold(page, 'Done');
  await shoot(page);
  check('shed notes and "Also in Home" show in Garden', (await seen(page.getByText('Roofing choices'))) && (await seen(page.getByText('Also in Home'))));
  if (!look.phone && !look.dark) {
    const rows = () => page.locator('[data-task]').evaluateAll((l) => l.map((r) => r.dataset.task));
    const before = await rows();
    const drag = async (from, to, below) => {
      const a = await page.locator(`[data-task="${from}"]`).boundingBox(), b = await page.locator(`[data-task="${to}"]`).boundingBox();
      await page.mouse.move(a.x + 220, a.y + a.height / 2); await page.mouse.down();
      await page.mouse.move(a.x + 225, a.y + a.height / 2 + 8, { steps: 4 });
      await page.mouse.move(b.x + 220, b.y + b.height * (below ? 0.9 : 0.1), { steps: 12 }); await settle(300);
      await page.mouse.up(); await settle(700);
    };
    const [one, two] = ['roofn', 'sizes'].sort((a, b) => before.indexOf(a) - before.indexOf(b));
    await drag(one, two, true);
    const after = await rows();
    check('dragging a note in its group changes the order', after.indexOf(one) > after.indexOf(two), `${before} -> ${after}`);
    await drag('mix', two, false);
    check("another topic's group does not take a note", (await api('/api/tasks/mix')).project_id === 'beds');
  }
});
scene('02-home-notes', ['light'], async (look, shoot) => {
  const page = await open({ ...look, at: area('home') });
  await segment(page, 'Show', 'Notes').click();
  await shoot(page);
  check('shed notes and "Also in Garden" show in Home', (await seen(page.getByText('Roofing choices'))) && (await seen(page.getByText('Also in Garden'))));
});
scene('03-topic-menu', ['light', 'dark'], async (look, shoot) => {
  const page = await open({ ...look, at: { ...inTopic('shed'), unfolded: ['home'] } });
  await button(page, 'More').click();
  await shoot(page);
  const side = page.getByLabel('Sidebar').first();
  check('closed ones are out of the sidebar', !(await side.getByText('Mend the fence').count()) && !(await side.getByText('Skating').count()));
  const items = await page.getByRole('menu').locator('[role^=menuitem]').allInnerTexts();
  check('menu has Close and no Done or Archive', items.some((t) => t.trim() === 'Close') && !items.some((t) => /Done|Archive|Canceled/.test(t)), items.map((t) => t.trim().replace(/\s+/g, ' ')).join(', '));
});
scene('04-close-topic', ['light', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: inTopic('shed') });
  if (look.phone) { await areasTab(page); await page.getByText('Build a tool shed').first().click(); await settle(); }
  await button(page, 'More').click();
  await page.getByRole('menuitem', { name: 'Close', exact: true }).click();
  await shoot(page);
  if (look.phone) return;
  await button(page, 'Close topic').click();
  await shoot(page, 'after');
  check('closing the topic showing goes to the Areas page', await seen(page.getByRole('heading', { name: 'Areas' })));
  await sleep(500);
  check('it is closed on the server', (await topic('shed')).closed);
  await undo(page);
  const back = await topic('shed');
  check('one Undo opens it again as it was', !back.closed && back.status === 'active' && back.archived_at === null);
});
scene('05-close-area', ['light', 'dark'], async (look, shoot) => {
  const page = await open({ ...look, at: area('garden') });
  await button(page, 'More').or(button(page, 'More for Garden')).first().click();
  await page.getByRole('menuitem', { name: 'Close', exact: true }).click();
  await shoot(page);
});
scene('06-areas-closed', ['light', 'dark', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: { page: 'interests' } });
  if (look.phone) await areasTab(page);
  await shoot(page, 'top');
  await unfold(page, CLOSED);
  await page.getByText('First tricks').first().scrollIntoViewIfNeeded();
  await shoot(page);
  check('Skating, Mend the fence and First tricks are listed', (await seen(page.getByText('Mend the fence'))) && (await seen(page.getByText('Closed with Skating'))));
  check('Reopen is on the screen', await inside(page, button(page, 'Reopen')));
  if (!look.dark && !look.phone) {
    await button(page, 'Reopen').nth(1).click();
    await shoot(page, 'reopened');
    check('toast says it reopened', await seen(page.getByText('Reopened Mend the fence')));
    check('reopened on the server', !(await topic('fence')).closed);
    await undo(page);
    check('one Undo closes it again', (await topic('fence')).closed);
  }
});
scene('07-closed-topic', ['light', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: inTopic('fence') });
  if (look.phone) { await areasTab(page); await unfold(page, CLOSED); await page.getByText('Mend the fence').first().click(); await settle(); }
  await shoot(page);
  check('Reopen is on the screen', await inside(page, button(page, 'Reopen')));
  check('its open task still shows', await seen(page.getByText('Replace two posts')));
});
scene('08-closed-area', ['light', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: area('skate') });
  if (look.phone) { await areasTab(page); await unfold(page, CLOSED); await page.getByText('Skating').first().click(); await settle(); }
  await shoot(page);
  check('Reopen is on the screen', await inside(page, button(page, 'Reopen')));
});
scene('09-home-closed-topics', ['light'], async (look, shoot) => {
  const page = await open({ ...look, at: area('home') });
  await unfold(page, 'Closed topics');
  await page.getByText('Mend the fence').first().scrollIntoViewIfNeeded();
  await shoot(page);
});
scene('11-reopen-with-area', ['light'], async (look, shoot) => {
  const page = await open({ ...look, at: inTopic('tricks') });
  await button(page, 'Reopen').click();
  await shoot(page);
  check('toast names the area too', await seen(page.getByText('Reopened First tricks and Skating')));
  await undo(page);
  check('one Undo closes both', (await topic('tricks')).closed);
});
scene('12-quick-add', ['light', 'dark', 'phone'], async (look, shoot) => {
  const page = await open({ ...look });
  if (look.phone) { await areasTab(page); await button(page, 'New').click(); await page.getByRole('menuitem', { name: 'Task' }).first().click(); } else await page.keyboard.press('c');
  await page.getByLabel('Title').fill('Paint the gate posts @mend');
  await shoot(page);
  check('it says the task reopens it', await seen(page.getByText('Mend the fence is closed: this reopens it')));
  await page.getByRole('combobox', { name: 'Topic or area' }).click();
  await settle();
  await page.getByRole('option').last().scrollIntoViewIfNeeded();
  await shoot(page, 'picker');
  await page.keyboard.press('Escape');
  await settle();
  if (!(await page.getByLabel('Title').count())) return check('Escape in the picker keeps the box', false);
  await segment(page, 'Kind', 'Note').click();
  await shoot(page, 'note');
  await segment(page, 'Kind', 'Task').click();
  await page.getByLabel('Title').press('Enter');
  await shoot(page, 'created');
  check('created and reopened', (await seen(page.getByText('and reopened Mend the fence'))) && !(await topic('fence')).closed);
  await undo(page);
  const left = JSON.stringify(await api('/api/tasks?project=fence').catch((e) => String(e)));
  check('one Undo takes the task away and closes the topic', (await topic('fence')).closed && !left.includes('Paint the gate posts'));
});
scene('15-settings', ['light', 'dark', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, lists: false });
  await button(page, 'Settings').click();
  await settle();
  await page.getByText('Open areas in').scrollIntoViewIfNeeded();
  await shoot(page);
  await segment(page, 'Open topics in', 'List').click();
  await segment(page, 'Open areas in', 'Tasks').click();
  await sleep(600);
  await shoot(page, 'picked');
  const saved = await api('/api/settings');
  check('the choice reaches the server', saved.topic_view === 'list' && saved.area_view === 'tasks');
});
scene('16-default-view', ['light', 'phone'], async (look, shoot) => {
  await api('/api/settings', 'PATCH', { topic_view: 'list', area_view: 'tasks' });
  const page = await open({ ...look, lists: false, at: { page: 'interests' } });
  const main = page.locator('main');
  const back = () => (look.phone ? areasTab(page) : page.getByRole('button', { name: 'Areas', exact: true }).first().click().then(() => settle()));
  const go = async (name) => { await back(); await main.getByText(name, { exact: true }).first().click(); await settle(700); };
  const picked = (group) => page.getByRole('radiogroup', { name: group, exact: true }).locator('[aria-checked=true]').innerText().then((t) => t.trim());
  if (look.phone) { await go('Raised beds'); await shoot(page, 'topic'); return check('a phone has no layout switch', !(await page.getByRole('radiogroup', { name: 'Layout' }).count())); }
  await go('Paint the hallway');
  await shoot(page, 'topic');
  check('a topic opens as a list', /List/.test(await picked('Layout')));
  await go('Home');
  await shoot(page, 'area');
  check('an area opens on tasks', /Tasks/.test(await picked('Show')));
  await go('Raised beds');
  await segment(page, 'Layout', 'Board').click();
  await shoot(page, 'switched');
  await go('Paint the hallway');
  check('another topic is still a list', /List/.test(await picked('Layout')));
  await go('Raised beds');
  check('the switched one is still a board', /Board/.test(await picked('Layout')));
  await page.reload();
  await sleep(1200);
  check('and after a reload', /Board/.test(await picked('Layout')));
});
scene('17-search', ['light'], async (look, shoot) => {
  const page = await open(look);
  await page.keyboard.press('Control+k');
  await settle();
  await page.keyboard.type('mend');
  await shoot(page);
  check('search finds it, marked Closed', await seen(page.getByRole('option', { name: /Mend the fence.*Closed/s })));
});
// The colors, scroll bars and open task of #689 and #690.
scene('20-inbox', ['light', 'dark', 'phone', 'phone-dark'], async (look, shoot) => {
  const page = await open({ ...look, at: { unfolded: ['home', 'garden'] } });
  if (look.phone) await page.getByLabel('Tabs').first().getByText('Inbox').click();
  else { await page.keyboard.press('j'); await page.keyboard.press('j'); await page.mouse.move(700, 700); await page.mouse.wheel(0, 40); }
  await shoot(page);
  if (look.phone) return check('the filters have no scroll bar of their own', !(await bars(page)).some((b) => b.includes('filters')));
  await page.getByLabel('Sidebar').first().getByText('Music').hover();
  await shoot(page, 'row-hover');
  await page.locator('main').getByRole('button', { name: /New task/ }).first().hover();
  await sleep(900);
  await shoot(page, 'tooltip');
});
const bars = (page) => page.evaluate(() => [...document.querySelectorAll('*')].filter((e) => /auto|scroll/.test(getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight + 1 && e.clientHeight > 0 && e.checkVisibility({ visibilityProperty: true })).map((e) => `${e.tagName.toLowerCase()}.${String(e.className).split(' ').slice(0, 2).join('.')} ${e.scrollHeight}/${e.clientHeight}`));
scene('21-task-page', ['light', 'dark'], async (look, shoot) => {
  const page = await open({ ...look });
  await row(page, 'Rehang the garden gate').click();
  await settle(900);
  await shoot(page);
  say(`  scrolls with the gate task open: ${(await bars(page)).join(' | ') || 'none'}`);
  await page.keyboard.press('Escape'); await settle(700);
  await row(page, 'Tune the piano').click();
  await settle(900);
  await shoot(page, 'short');
  say(`  scrolls with a short task open: ${(await bars(page)).join(' | ') || 'none'}`);
});
scene('22-side-bar', ['light', 'dark'], async (look, shoot) => {
  await api('/api/settings', 'PATCH', { open_in: 'side' });
  const page = await open({ ...look });
  await row(page, 'Rehang the garden gate').click();
  await settle(900);
  await shoot(page);
  await page.locator('main').getByRole('button', { name: 'More' }).first().click();
  await shoot(page, 'menu');
});
scene('23-board', ['light', 'dark'], async (look, shoot) => shoot(await open({ ...look, at: { layout: 'board' } })));
scene('24-canvas', ['light', 'dark'], async (look, shoot) => { const page = await open({ ...look, lists: false, at: area('garden') }); await sleep(900); await shoot(page); });
scene('25-areas', ['light', 'dark'], async (look, shoot) => shoot(await open({ ...look, at: { page: 'interests', unfolded: ['home', 'garden', 'music'] } })));

let failed = 0;
for (const { name, which, run } of scenes) {
  if (only && !only.some((o) => name.startsWith(o))) continue;
  for (const l of which) {
    say(`${name} ${l}`);
    await reset();
    let last;
    const shoot = (page, part) => ((last = page), shot(page, `${name}${part ? `-${part}` : ''}-${l}`));
    try {
      await run(looks[l], shoot);
    } catch (e) {
      failed++;
      say(`  STOPPED ${e.message.split('\n').slice(0, 6).join(' / ')}`);
      const page = last ?? browser.contexts().at(-1)?.pages()[0];
      await page?.screenshot({ path: `${OUT}/STOPPED-${name}-${l}.png` }).catch(() => {});
    }
    for (const c of browser.contexts()) await c.close();
  }
}
await browser.close();
await stop();
writeFileSync(`${OUT}/report.txt`, report.join('\n') + '\n');
console.log(`${failed} stopped`);
