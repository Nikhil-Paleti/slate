// Throwaway: the filter bar on every page that has it, pictured into one
// page and measured into the log.
import { spawn } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { chromium } from 'playwright';
import { NOW, seed } from './seed.mjs';

const url = 'http://127.0.0.1:7879';
const env = { ...process.env, LD_PRELOAD: '/usr/lib/x86_64-linux-gnu/faketime/libfaketimeMT.so.1', FAKETIME: `@${NOW}`, FAKETIME_DONT_FAKE_MONOTONIC: '1', TZ: 'UTC', RUST_LOG: 'warn', SLATE_DEV: 'sam', SLATE_DB: join(mkdtempSync(join(tmpdir(), 'slate-')), 'slate.db'), SLATE_ADDR: '127.0.0.1:7879' };
const server = spawn(resolve('slate-bin'), { env, stdio: 'inherit' });
for (let i = 0; i < 100 && !(await fetch(`${url}/healthz`).then((r) => r.ok, () => false)); i++) await sleep(100);

const desk = { viewport: { width: 1440, height: 900 } };
const looks = {
  light: desk,
  dark: { ...desk, colorScheme: 'dark' },
  laptop: { viewport: { width: 1280, height: 800 } },
  narrow: { viewport: { width: 900, height: 800 } },
  phone: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true },
  'phone-dark': { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, colorScheme: 'dark' },
};
const topic = (view, more = {}) => ({ page: 'tasks', project: 'shed', topicViews: { shed: view }, ...more });
const area = (view, more = {}) => ({ page: 'interest', interest: 'home', areaViews: { home: view }, ...more });
const red = (view, more = {}) => ({ page: 'interest', interest: 'garden', areaViews: { garden: view }, ...more });
const inbox = (more = {}) => ({ page: 'tasks', space: 'p', ...more });
const press = (sel) => (page) => page.locator(sel).first().click();
const chip = (kind) => press(`[data-filter="${kind}"]`);
const view = (name) => (page) => page.locator('.view-bar [role="radio"]', { hasText: name }).first().click();
const all = { status: ['in_progress', 'todo'], priority: ['1', '2'], label: ['errand'], due: ['week'] };
const PHONE = { inbox: ['Inbox'], topic: ['Areas', 'Build a tool shed'], area: ['Areas', 'Home'], red: ['Areas', 'Garden'] };
const screens = [
  { name: 'inbox', ui: inbox(), phone: 'inbox' },
  { name: 'inbox-one-on', ui: inbox({ filters: { 'inbox p': { status: ['in_progress', 'todo'] } } }), phone: 'inbox' },
  { name: 'inbox-all-on', ui: inbox({ filters: { 'inbox p': all } }), phone: 'inbox' },
  { name: 'inbox-none-fit', ui: inbox({ filters: { 'inbox p': { status: ['canceled'], label: ['idea'] } } }), phone: 'inbox' },
  { name: 'inbox-status-open', ui: inbox({ filters: { 'inbox p': { status: ['todo'] } } }), phone: 'inbox', then: chip('status') },
  { name: 'inbox-priority-open', ui: inbox({ filters: { 'inbox p': { priority: ['1', '3'] } } }), phone: 'inbox', then: chip('priority') },
  { name: 'inbox-area-open', ui: inbox({ filters: { 'inbox p': { area: ['home'] } } }), phone: 'inbox', then: chip('area') },
  { name: 'inbox-group-open', ui: inbox(), phone: 'inbox', then: (page) => page.getByRole('button', { name: /^Group: / }).click() },
  { name: 'inbox-board-done', ui: inbox({ layout: 'board', filters: { 'inbox p': { status: ['todo', 'done'] } } }) },
  { name: 'topic-list', ui: topic('list'), phone: 'topic' },
  { name: 'topic-board', ui: topic('board') },
  { name: 'topic-canvas', ui: topic('canvas') },
  { name: 'topic-canvas-filtered', ui: topic('canvas', { filters: { shed: { status: ['todo', 'in_progress'] } } }) },
  { name: 'topic-notes', ui: topic('list'), phone: 'topic', then: view('Notes') },
  { name: 'topic-state-open', ui: topic('list'), phone: 'topic', then: press('button[aria-label^="State: "]') },
  { name: 'topic-menu-open', ui: topic('list'), phone: 'topic', then: press('button[aria-label^="More for Build"]') },
  { name: 'area-list', ui: area('tasks'), phone: 'area' },
  { name: 'area-by-status', ui: area('tasks', { areaGroupBy: 'status', filters: { home: { status: ['todo', 'done'] } } }), phone: 'area' },
  { name: 'area-topic-open', ui: area('tasks'), phone: 'area', then: chip('topic') },
  { name: 'area-board', ui: area('board') },
  { name: 'area-canvas', ui: area('canvas') },
  { name: 'red-list', ui: red('tasks'), phone: 'red' },
  { name: 'red-some-on', ui: red('tasks', { filters: { garden: { status: ['todo', 'in_progress'], priority: ['1', '3'] } } }), phone: 'red' },
  { name: 'red-status-open', ui: red('tasks', { filters: { garden: { status: ['todo'] } } }), phone: 'red', then: chip('status') },
  { name: 'red-group-open', ui: red('tasks'), phone: 'red', then: (page) => page.getByRole('button', { name: /^Group: / }).click() },
  { name: 'red-board', ui: red('board') },
  { name: 'red-canvas', ui: red('canvas') },
];

/** What a picture can't be read for here: where each part of the bar is, and anything cut off or out of line. */
const measure = () => {
  const box = (el) => { const b = el.getBoundingClientRect(); return [b.x, b.y, b.width, b.height].map(Math.round); };
  const shown = (el) => el && el.getClientRects().length;
  const bar = document.querySelector('.view-bar');
  if (!shown(bar)) return { bar: null };
  const set = bar.querySelector('.mica-chip-set');
  const parts = { switch: bar.querySelector('.mica-segmented-control, [role="radiogroup"]'), end: bar.querySelector('.end > *'), mark: bar.querySelector('.mark') };
  const out = { bar: box(bar), h1: box(document.querySelector('main h1, h1')) };
  for (const [k, el] of Object.entries(parts)) if (shown(el)) out[k] = [...box(el), el.textContent.trim().replace(/\s+/g, ' ')];
  if (set) {
    out.unseen = [...set.querySelectorAll('.mica-filter-chip')].filter((c) => c.getBoundingClientRect().right > set.getBoundingClientRect().right + 1).length;
    out.set = box(set);
    out.slides = set.scrollWidth - set.clientWidth;
    out.chips = [...set.querySelectorAll('.mica-filter-chip')].map((c) => [...box(c), c.textContent.trim().replace(/\s+/g, ' ')]);
    out.clearAll = [...bar.querySelectorAll('.filters > .mica-button')].map(box)[0];
    out.cut = [...set.querySelectorAll('.mica-filter-chip-text')].filter((t) => t.scrollWidth > t.clientWidth).map((t) => t.textContent.trim());
  }
  out.pageWide = document.documentElement.scrollWidth - innerWidth;
  out.wide = [...document.querySelectorAll('main, main *')].filter((el) => shown(el) && el.getBoundingClientRect().right > innerWidth + 1 && !el.closest('.mica-chip-set, .mica-canvas-surface, .mica-board, svg')).slice(0, 5).map((el) => `${el.tagName}.${el.className} in ${el.closest('[class]')?.className} ${el.closest('section')?.getAttribute('aria-label')} "${el.textContent.trim().slice(0, 20)}" clip:${getComputedStyle(el.closest('[role="table"]') ?? el).clipPath}`);
  const first = document.querySelector('main .mica-list-group, main .board, main .mica-canvas-surface, main .mica-empty-state');
  if (first) out.first = box(first);
  const over = document.querySelector('.mica-menu, [role="menu"], .mica-sheet');
  if (shown(over)) out.over = [...box(over), over.innerText.trim().replace(/\s+/g, ' ').slice(0, 160)];
  if (shown(over)) {
    const rows = [...over.querySelectorAll('.mica-menu-row')];
    const label = (r) => r.querySelector('.mica-menu-label, .mica-filter-chip-text');
    out.rows = rows.length;
    out.icons = rows.filter((r) => r.querySelector('.mica-menu-icon > *')?.getBoundingClientRect().width > 8).length;
    out.labelsAt = [...new Set(rows.map((r) => Math.round(label(r)?.getBoundingClientRect().x)))];
    out.rowCut = rows.map(label).filter((l) => l && l.scrollWidth > l.clientWidth).map((l) => l.textContent.trim());
    out.offMiddle = rows.filter((r) => { const i = r.querySelector('.mica-menu-icon > *')?.getBoundingClientRect(), b = r.getBoundingClientRect(); return i && Math.abs(i.y + i.height / 2 - b.y - b.height / 2) > 1.5; }).length;
    out.offScreen = over.getBoundingClientRect().bottom > innerHeight + 1 || over.getBoundingClientRect().right > innerWidth + 1;
  }
  // Each strong color in the bar and in an open menu, as hue:how many; status and priority icons keep theirs.
  const pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const hue = (c) => {
    pen.clearRect(0, 0, 1, 1); pen.fillStyle = '#000'; pen.fillStyle = c; pen.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = pen.getImageData(0, 0, 1, 1).data;
    const max = Math.max(r, g, b), d = max - Math.min(r, g, b);
    if (a < 200 || d < 28) return null;
    return Math.round(60 * (max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4));
  };
  const hues = (root) => {
    const n = {};
    for (const el of root ? [root, ...root.querySelectorAll('*')] : []) {
      if (!shown(el) || el.closest('.mica-status-icon, .mica-priority-icon, [class*="status-icon"], [class*="priority-icon"]')) continue;
      const c = getComputedStyle(el);
      for (const [k, v] of [['bg', c.backgroundColor], ['text', c.color]]) { const h = hue(v); if (h !== null) (n[`${k} ${h}`] = (n[`${k} ${h}`] ?? 0) + 1); }
    }
    return n;
  };
  const probe = document.createElement('i'); probe.style.color = 'var(--mica-primary)'; document.body.append(probe);
  out.theme = [document.documentElement.dataset.micaAccent, getComputedStyle(probe).color, hue(getComputedStyle(probe).color)]; probe.remove();
  out.barHues = hues(bar);
  if (shown(over)) out.menuHues = hues(over);
  out.frame = getComputedStyle(document.body).backgroundColor;
  const state = document.querySelector('button[aria-label^="State: "]');
  if (shown(state)) out.state = box(state);
  return out;
};

const pictures = [];
let bad = 0;
const browserOf = () => chromium.launch({ ignoreDefaultArgs: ['--hide-scrollbars'] });
try {
  await seed(url);
  const browser = await browserOf();
  await Promise.all(Object.entries(looks).map(async ([look, options]) => {
    const phone = look.startsWith('phone');
    for (const s of screens) {
      if (phone && !s.phone) continue;
      const context = await browser.newContext({ ...options, timezoneId: 'UTC', locale: 'en-US', reducedMotion: 'reduce', serviceWorkers: 'block' });
      await context.clock.setFixedTime(new Date(`${NOW.replace(' ', 'T')}Z`));
      await context.addInitScript((ui) => localStorage.getItem('slate.ui') ?? localStorage.setItem('slate.ui', ui), JSON.stringify(s.ui));
      const page = await context.newPage();
      page.setDefaultTimeout(8000);
      const errors = [];
      page.on('pageerror', (e) => errors.push(e.message));
      page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
      try {
        await page.goto(url);
        if (phone) {
          const [tab, ...rest] = PHONE[s.phone];
          await page.getByLabel('Tabs', { exact: true }).getByText(tab, { exact: true }).first().click();
          for (const t of rest) await page.locator('main').getByText(t, { exact: true }).first().click();
        }
        await page.locator('.view-bar').first().waitFor();
        await s.then?.(page);
        await page.evaluate(() => document.fonts.ready);
        await sleep(500);
        pictures.push([s.name, look, (await page.screenshot({ animations: 'disabled' })).toString('base64')]);
        console.log(`${s.name} ${look} ${JSON.stringify(await page.evaluate(measure))}${errors.length ? ` ERRORS ${JSON.stringify(errors)}` : ''}`);
        if (errors.length) bad++;
      } catch (e) {
        bad++;
        console.log(`${s.name} ${look} FAILED ${e.message.split('\n')[0]} ${JSON.stringify(errors)}`);
        await page.screenshot().then((b) => pictures.push([`${s.name} (failed)`, look, b.toString('base64')]), () => {});
      }
      await context.close();
    }
  }));
  await browser.close();
} finally {
  server.kill();
}
const order = [...screens.map((s) => s.name)];
pictures.sort((a, b) => order.indexOf(a[0]) - order.indexOf(b[0]));
writeFileSync('look.html', `<!doctype html><meta charset="utf-8"><title>Filter bar</title><style>body{font:14px system-ui;margin:24px;background:#888}figure{display:inline-block;margin:8px;vertical-align:top}img{max-width:700px;max-height:700px;display:block}</style>${pictures.map(([n, l, b]) => `<figure><figcaption>${n}, ${l}</figcaption><img src="data:image/png;base64,${b}"></figure>`).join('')}`);
console.log(`${pictures.length} pictures, ${bad} with something wrong`);
process.exitCode = bad ? 1 : 0;
