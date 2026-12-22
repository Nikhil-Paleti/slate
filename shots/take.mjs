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
  server = spawn('built/slate', { env: { ...process.env, SLATE_DEV: 'sam', SLATE_SIGN_OUT_URL: 'https://login.example.test/logout', SLATE_DB: DB, SLATE_ADDR: '127.0.0.1:7879' }, stdio: 'ignore' });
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
async function open({ dark = false, phone = false, at = {}, lists = true, height, width } = {}) {
  const context = await browser.newContext({
    viewport: phone ? { width: 390, height: 844 } : { width: width ?? 1440, height: height ?? 900 },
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
  page.on('pageerror', (e) => say(`  PAGE ERROR ${e.stack ?? e.message}`));
  page.on('console', (m) => m.type() === 'error' && say(`  console: ${m.text().slice(0, 200)}`));
  await page.goto(B);
  await page.getByText(phone && !['archive', 'review'].includes(at.page) ? 'Areas' : 'Inbox').first().waitFor();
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


const ALL = ['light', 'dark', 'phone', 'phone-dark'];
const tab = async (page, name) => { await page.getByLabel('Tabs').first().getByText(name, { exact: true }).click(); await settle(700); };
const main = (page) => page.locator('main').first();
const foldAll = async (page, title) => { const l = page.locator('.mica-list-group-toggle', { hasText: title }); if (await l.count()) { await l.last().click(); await settle(); } };
/** Everything that scrolls up and down, and anything cut or running off the side. */
const bars = (page) => page.evaluate(() => [...document.querySelectorAll('*')].filter((e) => /auto|scroll/.test(getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight + 1 && e.clientHeight > 0 && e.checkVisibility({ visibilityProperty: true })).map((e) => `${e.tagName.toLowerCase()}.${String(e.className).split(' ').slice(0, 2).join('.')} ${e.scrollHeight}/${e.clientHeight}`));
const cut = (page) => page.evaluate(() => [...document.querySelectorAll('button, input, .mica-segmented-control, .mica-select-value, label, h1, h2')].filter((e) => e.checkVisibility({ visibilityProperty: true }) && e.clientWidth > 0 && e.scrollWidth > e.clientWidth + 1).map((e) => `${e.tagName.toLowerCase()}.${String(e.className).split(' ')[0]} "${(e.getAttribute('aria-label') ?? e.placeholder ?? e.textContent).trim().slice(0, 30)}" ${e.scrollWidth}/${e.clientWidth}`));
const facts = async (page, what) => { say(`  ${what} scrolls: ${(await bars(page)).join(' | ') || 'none'}`); const c = await cut(page); if (c.length) say(`  ${what} cut: ${c.join(' | ')}`); };
/** Left edges of the page title and its lists. */
const edges = async (page, what) => { const e = await page.evaluate(() => { const x = (s) => [...new Set([...document.querySelectorAll('main ' + s)].filter((e) => e.checkVisibility({ visibilityProperty: true })).map((e) => Math.round(e.getBoundingClientRect().x)))]; return { title: x('h1'), rows: x('.mica-list-row'), columns: x('.mica-column-row') }; }); say(`  ${what} edges: ${JSON.stringify(e)}`); };

scene('01-inbox', ALL, async (look, shoot) => {
  const page = await open({ ...look, at: { unfolded: ['home', 'garden'] } });
  if (look.phone) await tab(page, 'Inbox'); else { await page.keyboard.press('j'); await page.keyboard.press('j'); await page.mouse.move(700, 850); }
  await shoot(page); await facts(page, 'inbox'); await edges(page, 'inbox');
  await page.mouse.move(700, 600); await main(page).locator('.rows').evaluate((e) => (e.scrollTop = 300)); await shoot(page, 'scrolled');
  if (look.phone) return;
  await page.getByRole('button', { name: 'New task' }).first().hover(); await sleep(900); await shoot(page, 'tooltip');
  await button(page, 'More').first().click(); await shoot(page, 'menu');
});
scene('02-board', ['light', 'dark'], async (look, shoot) => { const page = await open({ ...look, at: { layout: 'board' } }); const d = page.locator('.mica-card-disclosure button, .kids button').first(); if (await d.count()) await d.click(); await shoot(page); await facts(page, 'board'); });
scene('03-topic', ALL, async (look, shoot) => {
  const page = await open({ ...look, at: { ...inTopic('shed'), unfolded: ['home'] } });
  if (look.phone) { await tab(page, 'Areas'); await page.getByText('Build a tool shed').first().click(); await settle(700); }
  await shoot(page); await edges(page, 'topic'); await facts(page, 'topic');
  await segment(page, 'Show', 'Notes').click(); await shoot(page, 'notes');
  if (look.phone) return;
  await segment(page, 'Show', 'Tasks').click(); await segment(page, 'Layout', 'Board').click(); await shoot(page, 'board');
});
scene('04-area', ALL, async (look, shoot) => {
  const page = await open({ ...look, at: area('garden') });
  if (look.phone) { await tab(page, 'Areas'); await main(page).getByText('Garden', { exact: true }).first().click(); await settle(700); }
  await shoot(page, 'tasks'); await edges(page, 'area'); await facts(page, 'area');
  await main(page).evaluate((e) => (e.scrollTop = 9999)); await shoot(page, 'tasks-end');
  await main(page).evaluate((e) => (e.scrollTop = 0));
  await segment(page, 'Show', 'Notes').click(); await shoot(page, 'notes');
  if (look.phone) return;
  await segment(page, 'Show', 'Canvas').click(); await sleep(900); await shoot(page, 'canvas');
  await page.locator('.off-links button').first().click(); await shoot(page, 'canvas-links');
});
scene('05-areas', ALL, async (look, shoot) => {
  const page = await open({ ...look, at: { page: 'interests' } });
  if (look.phone) await tab(page, 'Areas');
  await shoot(page); await facts(page, 'areas');
  await foldAll(page, 'Closed'); await main(page).evaluate((e) => (e.scrollTop = 9999)); await shoot(page, 'closed');
});
scene('06-sort', ALL, async (look, shoot) => {
  const page = await open({ ...look, at: { page: 'sort' } });
  if (look.phone) { await tab(page, 'Areas'); await button(page, 'Sort them').click(); await settle(700); }
  await main(page).locator('.mica-list-row').first().click(); await shoot(page); await facts(page, 'sort'); await edges(page, 'sort');
});
scene('07-task', ALL, async (look, shoot) => {
  const page = await open({ ...look });
  if (look.phone) await tab(page, 'Inbox');
  await row(page, 'Rehang the garden gate').click(); await settle(900); await shoot(page); await facts(page, 'gate task');
  if (look.phone) { await button(page, 'Details').click(); await settle(700); await shoot(page, 'details'); return; }
  await page.locator('.details').evaluate((e) => (e.scrollTop = 9999)); await shoot(page, 'details-end');
  await page.keyboard.press('Escape'); await settle(700);
  await row(page, 'Tune the piano').click(); await settle(900); await shoot(page, 'short'); await facts(page, 'short task');
});
scene('08-side-bar', ['light', 'dark'], async (look, shoot) => {
  await api('/api/settings', 'PATCH', { open_in: 'side' });
  const page = await open({ ...look });
  await row(page, 'Rehang the garden gate').click(); await settle(900); await shoot(page); await facts(page, 'side bar');
});
scene('09-today', ALL, async (look, shoot) => { const page = await open({ ...look, at: { page: 'today' } }); if (look.phone) await tab(page, 'Today'); await shoot(page); await edges(page, 'today'); await facts(page, 'today'); await main(page).evaluate((e) => (e.scrollTop = 9999)); await shoot(page, 'end'); });
scene('10-upcoming', ['light', 'dark'], async (look, shoot) => { const page = await open({ ...look, at: { page: 'upcoming' } }); await shoot(page); await edges(page, 'upcoming'); });
scene('11-calendar', ALL, async (look, shoot) => { const page = await open({ ...look, at: { page: 'calendar', calendarTracked: true } }); if (look.phone) await tab(page, 'Calendar'); await shoot(page); await facts(page, 'calendar'); if (!look.phone) { await segment(page, 'View', 'Month').click(); await shoot(page, 'month'); } });
scene('12-habits', ALL, async (look, shoot) => {
  const page = await open({ ...look, at: { page: 'habits' } }); if (look.phone) await tab(page, 'Habits');
  await shoot(page); await edges(page, 'habits'); await facts(page, 'habits');
  await main(page).getByText('Practice scales').first().click(); await settle(900); await shoot(page, 'open'); await facts(page, 'habit panel');
  await page.keyboard.press('Escape'); await settle(700);
  if (look.phone) { await button(page, 'New').click(); await page.getByRole('menuitem', { name: 'Habit' }).click(); } else await button(page, 'New habit').click();
  await shoot(page, 'new');
});
scene('13-review', ALL, async (look, shoot) => { const page = await open({ ...look, at: { page: 'review' } }); const t = button(page, 'Show tasks'); if (await t.count()) await t.click(); await shoot(page); await edges(page, 'review'); await facts(page, 'review'); });
scene('14-archive', ALL, async (look, shoot) => {
  const page = await open({ ...look, at: { page: 'archive' } });
  await shoot(page); await edges(page, 'archive'); await facts(page, 'archive');
  await page.getByLabel('Search past work').fill('fence'); await shoot(page, 'search');
  if (!look.phone) { await page.getByText('Any topic', { exact: true }).first().click(); await shoot(page, 'topic-list'); }
});
for (const [i, id] of ['spaces', 'tasks', 'areas', 'day', 'archive', 'device'].entries()) scene(`15-settings-${i + 1}-${id}`, ['light', 'dark'], async (look, shoot) => { const page = await open({ ...look }); await button(page, 'Settings').click(); await page.getByRole('navigation', { name: 'Sections' }).getByRole('button').nth(i).click(); await page.mouse.move(1200, 850); await shoot(page); await edges(page, id); await facts(page, id); });
scene('16-settings', ['phone', 'phone-dark'], async (look, shoot) => { const page = await open({ ...look }); await button(page, 'Settings').click(); await shoot(page, '1'); await facts(page, 'settings'); for (const [n, y] of [[2, 700], [3, 9999]]) { await page.evaluate((y) => (document.querySelector('main.settings').scrollTop = y), y); await shoot(page, String(n)); } });
scene('17-quick-add', ALL, async (look, shoot) => {
  const page = await open({ ...look });
  if (look.phone) { await tab(page, 'Areas'); await button(page, 'New').click(); await page.getByRole('menuitem', { name: 'Task' }).first().click(); } else await page.keyboard.press('c');
  await page.getByLabel('Title').fill('Paint the gate posts'); await shoot(page); await facts(page, 'quick add');
  await page.getByRole('combobox', { name: 'Topic or area' }).click(); await shoot(page, 'picker');
});
scene('18-search', ALL, async (look, shoot) => { const page = await open(look); if (look.phone) await button(page, 'Search').first().click(); else await page.keyboard.press('Control+k'); await settle(); await shoot(page, 'start'); await page.keyboard.type('gar'); await shoot(page); await facts(page, 'search'); });
scene('19-dialogs', ['light', 'dark', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: { page: 'interests' } }); if (look.phone) await tab(page, 'Areas');
  await button(page, 'More for Garden').first().click(); await shoot(page, 'area-menu');
  await page.getByRole('menuitem', { name: /Edit/ }).first().click(); await shoot(page, 'area-edit'); await page.locator('#i-icon').click(); await shoot(page, 'area-icons'); await page.keyboard.press('Escape'); await settle(); await page.keyboard.press('Escape'); await settle();
  const next = await open({ ...look, at: { page: 'interests' } }); if (look.phone) { await tab(next, 'Areas'); await button(next, 'New').click(); await next.getByRole('menuitem', { name: 'Topic' }).click(); } else await button(next, 'New topic').first().click();
  await shoot(next, 'new-topic');
});
scene('20-hours', ['light', 'phone'], async (look, shoot) => { const page = await open(look); await button(page, 'Settings').click(); await button(page, 'Set hours').first().click(); await shoot(page); await page.keyboard.press('Escape'); await settle(); await button(page, 'New space').first().click(); await shoot(page, 'new-space'); });
scene('21-timer', ['light', 'phone'], async (look, shoot) => { await api('/api/tasks/tape/timer', 'POST', {}).catch((e) => say(`  no timer: ${e.message}`)); const page = await open({ ...look }); if (look.phone) await tab(page, 'Inbox'); await shoot(page); });
scene('22-widths', ['light'], async (look, shoot) => { for (const width of [700, 820, 1024, 1180, 1280]) { const page = await open({ ...look, width, height: 900 }); await shoot(page, String(width)); await facts(page, `inbox at ${width}`); } });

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
