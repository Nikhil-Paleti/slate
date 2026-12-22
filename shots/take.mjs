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
  page.on('pageerror', (e) => say(`  PAGE ERROR ${e.message}`));
  page.on('console', (m) => m.type() === 'error' && say(`  console: ${m.text().slice(0, 200)}`));
  await page.goto(B);
  await page.getByText(at.settings ? 'Tasks and notes' : phone ? 'Areas' : 'Inbox').first().waitFor();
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

const settings = (page) => page.getByRole('main', { name: 'Settings' });
const name = (page, text) => page.getByRole('navigation', { name: 'Sections' }).getByRole('button', { name: text, exact: true });
const gear = (page) => page.getByRole('button', { name: 'Settings', exact: true });
const fits = (page) => page.evaluate(() => {
  const m = document.querySelector('main.settings'), r = m.getBoundingClientRect();
  return [...m.querySelectorAll('button, input, .mica-segmented-control, .mica-list-row')].filter((e) => { const b = e.getBoundingClientRect(); return b.width && (b.right > r.right + 1 || b.left < r.left - 1); }).map((e) => `${e.tagName} ${e.getAttribute('aria-label') ?? e.textContent.trim().slice(0, 30)}`);
});
const SECTIONS = ['Spaces and hours', 'Tasks and notes', 'Areas and topics', 'Your day', 'Archive', 'This device'];

scene('01-computer', ['light', 'dark'], async (look, shoot) => {
  const page = await open(look);
  await gear(page).click();
  for (const [i, title] of SECTIONS.entries()) {
    await name(page, title).click();
    await page.mouse.move(1100, 700);
    await shoot(page, `${i + 1}-${title.toLowerCase().replaceAll(' ', '-')}`);
    check(`${title} shows alone`, (await settings(page).locator('section').count()) === 1 && (await seen(page.getByRole('heading', { name: title }))));
  }
  const out = await fits(page);
  check('nothing runs off the side', !out.length, out.join(', '));
});
scene('02-phone', ['phone', 'phone-dark'], async (look, shoot) => {
  const page = await open(look);
  await gear(page).click();
  await shoot(page, '1-top');
  check('it opens at the very top', (await settings(page).evaluate((m) => m.scrollTop)) === 0);
  check('every section is there, with no list of names', (await settings(page).locator('section').count()) === 6 && !(await page.getByRole('navigation', { name: 'Sections' }).count()));
  const out = await fits(page);
  check('nothing runs off the side', !out.length, out.join(', '));
  await page.evaluate(() => (document.querySelector('main.settings').scrollTop = 560));
  await shoot(page, '2-middle');
  await page.evaluate(() => (document.querySelector('main.settings').scrollTop = 9999));
  await shoot(page, '3-bottom');
  await button(page, 'Back').click();
  await shoot(page, '4-back');
  check('Back shows Today again', await seen(page.getByRole('heading', { name: 'Today' })));
});
scene('03-tablet', ['light'], async (look, shoot) => {
  for (const width of [820, 1024, 1180]) {
    const page = await open({ ...look, width, height: 1000 });
    await gear(page).click();
    await shoot(page, String(width));
    const out = await fits(page);
    check(`nothing runs off the side at ${width}`, !out.length, out.join(', '));
  }
});
scene('04-back', ['light'], async (look, shoot) => {
  const page = await open(look);
  await page.locator('main').first().evaluate((m) => { const s = [...m.querySelectorAll('*'), m].find((e) => e.scrollHeight > e.clientHeight + 40 && /auto|scroll/.test(getComputedStyle(e).overflowY)); s.scrollTop = 300; s.dataset.held = '1'; });
  const top = () => page.locator('[data-held]').evaluate((e) => e.scrollTop);
  const was = await top();
  await gear(page).click(); await settle();
  await button(page, 'Back').click(); await settle();
  check('Back returns to the same place in the list', was > 0 && (await top()) === was, `${was} -> ${await top()}`);
  await gear(page).click(); await settle();
  await page.keyboard.press('Escape'); await settle();
  check('Escape goes back', !(await settings(page).count()));
  await page.evaluate(() => (document.querySelector('[data-held]').scrollTop = 0));
  await row(page, 'Rehang the garden gate').click(); await settle(900);
  await gear(page).click(); await settle();
  await shoot(page, 'over-a-task');
  check('the address is not the task while Settings shows', new URL(page.url()).pathname === '/');
  await page.goBack(); await settle(700);
  await shoot(page, 'task-again');
  check("the browser's Back returns to the task", !(await settings(page).count()) && /^\/t\/PER-/.test(new URL(page.url()).pathname) && (await seen(page.locator('.task-page'))));
  check('it still says where the task is in the list', await seen(page.locator('.task-page .at')));
  await page.goBack(); await settle(700);
  check('and Back again to the list', !(await page.locator('.task-page').count()));
  await gear(page).click(); await name(page, 'Your day').click(); await settle();
  await page.reload(); await sleep(1500);
  check('a reload stays on the section', await seen(page.getByRole('heading', { name: 'Your day' })));
  await page.getByLabel('Sidebar').first().getByText('Calendar').click(); await settle();
  await shoot(page, 'left-for-calendar');
  check('the sidebar leaves Settings', !(await settings(page).count()));
  await page.keyboard.press('Control+k'); await settle();
  await page.keyboard.type('manage'); await settle(); await page.keyboard.press('Enter'); await settle();
  check('Manage spaces in search opens Spaces and hours', await seen(page.getByRole('heading', { name: 'Spaces and hours' })));
});
scene('05-set-your-hours', ['phone', 'phone-dark'], async (look, shoot) => {
  const page = await open({ ...look, at: { space: 's', page: 'today' } });
  await shoot(page, 'today');
  await button(page, 'Set your hours').click();
  await shoot(page, 'landed');
  check('it lands on Spaces and hours', await page.getByRole('heading', { name: 'Spaces and hours' }).evaluate((h) => { const b = h.getBoundingClientRect(); return b.top >= 60 && b.bottom < innerHeight; }));
  await button(page, 'Set hours').last().click();
  await shoot(page, 'hours');
  check('the hours open over Settings', (await seen(page.getByRole('dialog', { name: /Side projects/ }))) && (await settings(page).count()) === 1);
});
scene('06-spaces', ['light', 'dark', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: { settings: 'spaces' } });
  await button(page, 'More for Side projects').click();
  await shoot(page, 'menu');
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  await shoot(page, 'rename');
  await page.keyboard.press('Escape'); await settle();
  check('Escape in the dialog leaves Settings open', (await settings(page).count()) === 1);
  await button(page, 'New space').click();
  await page.getByLabel('Name').fill('Garden club');
  await shoot(page, 'new');
  await page.getByLabel('Name').press('Enter');
  await shoot(page, 'made');
  check('a new space leaves him in Settings', (await seen(settings(page).getByText('Garden club'))) && (await settings(page).count()) === 1);
  await button(page, 'More for Side projects').click();
  await page.getByRole('menuitem', { name: 'Delete' }).click();
  await shoot(page, 'delete');
  await button(page, 'Delete space').click(); await settle();
  await shoot(page, 'deleted');
  await undo(page);
  check('one Undo brings it back', await seen(settings(page).getByText('Side projects')));
  for (const s of ['Side projects', 'Garden club', 'Personal']) {
    await button(page, `More for ${s}`).click();
    await page.getByRole('menuitem', { name: 'Delete' }).click(); await settle();
    if (await button(page, 'Delete space').count()) await button(page, 'Delete space').click();
    await settle(700);
  }
  await shoot(page, 'none');
  check('with none left it says so', await seen(settings(page).getByText('No spaces yet')));
});
scene('07-values', ['light', 'phone'], async (look, shoot) => {
  const page = await open({ ...look, at: { settings: 'archive' } });
  const field = page.getByLabel('Days before closed work is archived');
  check('a reload on a section shows it', await field.evaluate((e) => { const b = e.getBoundingClientRect(); return b.top > 60 && b.bottom < innerHeight; }));
  await field.fill('soon'); await field.press('Enter');
  await shoot(page, 'wrong');
  await field.fill('60'); await field.press('Enter');
  await shoot(page, 'set');
  await sleep(500);
  check('the delay reaches the server', (await api('/api/settings')).archive_after_days === 60);
  if (!look.phone) await name(page, 'Your day').click();
  await page.getByLabel('Evening starts').first().scrollIntoViewIfNeeded();
  await api('/api/settings', 'PATCH', { evening_at: '20:30' }); await settle(900);
  await shoot(page, 'evening');
  if (!look.phone) await name(page, 'This device').click();
  await button(page, 'Sign out').click();
  await shoot(page, 'sign-out');
});
scene('08-side-bar', ['light'], async (look, shoot) => {
  await api('/api/settings', 'PATCH', { open_in: 'side' });
  const page = await open(look);
  await row(page, 'Rehang the garden gate').click(); await settle(900);
  await gear(page).click(); await settle(700);
  await shoot(page);
  await button(page, 'Back').first().click(); await settle(700);
  await shoot(page, 'back');
  check('Back brings the side bar again', await seen(page.locator('.task-panel')));
});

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
