// Throwaway: the app in its theme color, blue and then violet, pictured into
// one page, with what each one shows in the log.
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
const hand = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true };
const looks = { light: desk, dark: { ...desk, colorScheme: 'dark' }, phone: hand, 'phone-dark': { ...hand, colorScheme: 'dark' } };

const tab = (...texts) => async (page) => {
  const [first, ...rest] = texts;
  await page.getByLabel('Tabs', { exact: true }).getByText(first, { exact: true }).first().click();
  for (const t of rest) await page.locator('main').getByText(t, { exact: true }).first().click();
};
const press = (text) => (page) => page.locator('main').getByText(text, { exact: true }).first().click();
const unfolded = ['home', 'garden'];
const area = (id) => ({ page: 'interest', interest: id, areaViews: { [id]: 'tasks' }, unfolded });
const topic = (id) => ({ page: 'tasks', project: id, topicViews: { [id]: 'list' }, unfolded });
const menu = (name) => async (page) => {
  await page.getByRole('button', { name: new RegExp(`^More( for ${name})?$`) }).filter({ visible: true }).first().click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
};
/** `theme` is the color the whole app should be in; none means the one from Settings. */
const screens = [
  { name: 'inbox-with-a-red-area-in-the-menu', ui: { page: 'tasks', unfolded }, phone: tab('Inbox'), see: 'Fix the dripping tap' },
  { name: 'red-area-open', theme: 'red', ui: area('home'), phone: tab('Areas', 'Home'), see: 'Fix the dripping tap' },
  { name: 'topic-in-the-red-area', theme: 'red', ui: topic('shed'), phone: tab('Areas', 'Build a tool shed'), see: 'Order the timber' },
  { name: 'task-opened-from-that-topic', theme: 'red', ui: topic('shed'), phone: tab('Areas', 'Build a tool shed'), then: press('Order the timber'), see: 'Priority', small: 'Details' },
  { name: 'the-same-kind-of-task-from-inbox', ui: { page: 'tasks', unfolded }, phone: tab('Inbox'), then: press('Fix the dripping tap'), see: 'Priority', small: 'Details' },
  { name: 'topic-with-its-own-color', theme: 'cyan', ui: topic('hall'), phone: tab('Areas', 'Paint the hallway'), see: 'Tape the edges' },
  { name: 'inbox-straight-after', ui: area('home'), phone: async (page) => (await tab('Areas', 'Home')(page), await tab('Inbox')(page)), then: (page) => page.getByLabel('Sidebar', { exact: true }).getByText('Inbox', { exact: true }).click(), see: 'Renew the car papers' },
  { name: 'area-with-no-color', ui: area('garden'), phone: tab('Areas', 'Garden'), see: 'Set up drip watering' },
  { name: 'areas', ui: { page: 'interests' }, phone: tab('Areas'), see: 'Raised beds' },
  { name: 'board', ui: { page: 'tasks', layout: 'board', unfolded }, see: 'Fix the dripping tap' },
  { name: 'today', ui: { page: 'today' }, phone: tab('Today'), see: 'Draw the shed to scale' },
  { name: 'calendar', ui: { page: 'calendar' }, see: 'Draw the shed to scale' },
  { name: 'habits', ui: { page: 'habits' }, phone: tab('Habits'), see: 'Water the pots' },
  { name: 'habit-open', ui: { page: 'habits' }, phone: tab('Habits'), then: press('Practice scales'), see: 'Schedule' },
  { name: 'edit-the-red-area', theme: 'red', ui: area('home'), phone: tab('Areas', 'Home'), then: menu('Home'), see: 'Edit area' },
  { name: 'edit-a-topic', theme: 'red', ui: topic('shed'), phone: tab('Areas', 'Build a tool shed'), then: menu('Build a tool shed'), see: 'Edit Build a tool shed' },
  { name: 'settings-theme', ui: { page: 'tasks', settings: 'theme' }, phone: () => {}, see: 'Theme color' },
];

/** The theme showing, and everything in a color saved for an area, a topic or a habit (red, teal, pink) besides labels and priorities. */
const measure = () => {
  const probe = document.createElement('i');
  document.body.append(probe);
  const rgb = (value) => ((probe.style.color = value), getComputedStyle(probe).color);
  const picked = new Map(['red', 'teal', 'pink'].flatMap((h) => ['', '-soft', '-text'].map((s) => [rgb(`var(--mica-label-${h}${s})`), `${h}${s}`])));
  const root = document.documentElement;
  const dark = matchMedia('(prefers-color-scheme: dark)').matches;
  const out = {
    accent: root.dataset.micaAccent,
    primary: rgb('var(--mica-primary)'),
    frame: rgb('var(--mica-frame)'),
    bars: [...document.querySelectorAll('meta[name="theme-color"]')].filter((m) => m.media.includes('dark') === dark).map((m) => m.content)[0],
    wide: root.scrollWidth - innerWidth,
    saved: [],
  };
  // The hue of each in OKLab, in degrees: greys and buttons should share one.
  const hue = (css) => {
    const [r, g, b] = css.match(/[\d.]+/g).map((v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459075 * b);
    const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const k = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return Math.round((Math.atan2(0.0259040371 * l + 0.7827717662 * m - 0.808675766 * k, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * k) * 180) / Math.PI + 360) % 360;
  };
  out.hues = { frame: hue(out.frame), menu: hue(rgb('var(--mica-surface-container-high)')), text: hue(rgb('var(--mica-on-surface-variant)')), button: hue(out.primary) };
  out.apart = Math.max(...Object.values(out.hues).map((h) => Math.abs(((h - out.hues.button + 540) % 360) - 180)));
  probe.remove();
  for (const el of document.querySelectorAll('body *')) {
    if (!el.getClientRects().length || el.closest('.mica-badge, .mica-priority-icon, .mica-status-icon')) continue;
    const s = getComputedStyle(el);
    for (const prop of ['backgroundColor', 'color', 'fill', 'stroke', 'borderTopColor']) if (picked.has(s[prop])) out.saved.push(`${el.tagName}.${el.getAttribute('class')} ${prop} ${picked.get(s[prop])}`);
  }
  out.saved = [...new Set(out.saved)].slice(0, 5);
  const picker = document.querySelector('.mica-accent-picker');
  if (picker) {
    const b = picker.getBoundingClientRect();
    out.picker = [b.x, b.y, b.width, b.height].map(Math.round);
    out.chosen = picker.querySelector('[aria-checked="true"]')?.getAttribute('aria-label') ?? 'none';
  }
  return out;
};

/** Opens the red area from Inbox and goes back, reading every frame: does the page ever show in the wrong color, or move? */
async function watch(browser, look) {
  const context = await browser.newContext({ ...looks[look], timezoneId: 'UTC', locale: 'en-US', serviceWorkers: 'block' });
  await context.addInitScript((ui) => localStorage.getItem('slate.ui') ?? localStorage.setItem('slate.ui', ui), JSON.stringify({ space: 'p', page: 'tasks', unfolded, areaViews: { home: 'tasks' } }));
  const page = await context.newPage();
  await page.goto(url);
  const side = page.getByLabel('Sidebar', { exact: true });
  await side.getByText('Home', { exact: true }).waitFor();
  await sleep(500);
  for (const to of ['Home', 'Inbox']) {
    await page.evaluate(() => {
      const seen = (window.seen = []);
      const boxes = () => [...document.querySelectorAll('.mica-nav-item, .mica-sidebar')].map((e) => { const b = e.getBoundingClientRect(); return [b.x, b.y, b.width, b.height].map(Math.round).join(' '); }).join('|');
      const start = boxes();
      const t0 = performance.now();
      const read = () => {
        const css = (sel) => { const e = document.querySelector(sel); return e ? getComputedStyle(e).backgroundColor : ''; };
        seen.push([document.querySelector('.main h1')?.textContent.trim(), document.documentElement.dataset.micaAccent, css('body'), css('.mica-sidebar .mica-button'), boxes() === start ? 'still' : 'moved']);
        if (performance.now() - t0 < 1500) requestAnimationFrame(read);
      };
      requestAnimationFrame(read);
    });
    await side.getByText(to, { exact: true }).first().click();
    await sleep(1700);
    const seen = await page.evaluate(() => window.seen);
    const steps = seen.map((f) => f.join(' ; ')).filter((f, i, a) => f !== a[i - 1]);
    const wrong = seen.filter(([title, accent]) => (title === 'Home') !== (accent === 'red')).length;
    if (wrong || seen.some((f) => f[4] === 'moved')) bad++;
    console.log(`switch to ${to} | ${look} | ${seen.length} frames, ${wrong} in the wrong color\n    ${steps.join('\n    ')}`);
  }
  await context.close();
}

const pictures = [];
let bad = 0;
let theme = 'blue';
async function open(browser, look, s, more) {
  const context = await browser.newContext({ ...looks[look], timezoneId: 'UTC', locale: 'en-US', reducedMotion: 'reduce', serviceWorkers: 'block' });
  await context.clock.setFixedTime(new Date(`${NOW.replace(' ', 'T')}Z`));
  await context.addInitScript((ui) => localStorage.getItem('slate.ui') ?? localStorage.setItem('slate.ui', ui), JSON.stringify({ space: 'p', ...s.ui }));
  const page = await context.newPage();
  page.setDefaultTimeout(8000);
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  const name = `${s.name}${more ? `, ${more}` : ''}`;
  try {
    await page.goto(url + (s.path ?? ''));
    if (look.startsWith('phone')) await s.phone(page);
    if (!look.startsWith('phone') || s.name !== 'inbox-straight-after') await s.then?.(page);
    await page.getByText((look.startsWith('phone') && s.small) || s.see, { exact: true }).filter({ visible: true }).first().waitFor();
    await page.evaluate(() => document.fonts.ready);
    await sleep(500);
    pictures.push([name, look, (await page.screenshot({ animations: 'disabled' })).toString('base64')]);
    const found = await page.evaluate(measure);
    const want = s.theme ?? theme;
    if (errors.length || found.saved.length || found.wide > 0 || found.accent !== want) bad++;
    console.log(`${name} | ${look} | ${found.accent === want ? '' : `SHOULD BE ${want} `}${JSON.stringify(found)}${errors.length ? ` ERRORS ${JSON.stringify(errors)}` : ''}`);
  } catch (e) {
    bad++;
    console.log(`${name} | ${look} | FAILED ${e.message.split('\n')[0]} ${JSON.stringify(errors)}`);
    await page.screenshot().then((b) => pictures.push([`${name} (failed)`, look, b.toString('base64')]), () => {});
  }
  await context.close();
}

const round = (browser, more, list = screens) =>
  Promise.all(Object.keys(looks).map(async (look) => {
    for (const s of list) if (s.phone || !look.startsWith('phone')) await open(browser, look, s, more);
  }));

try {
  await seed(url);
  const browser = await chromium.launch({ ignoreDefaultArgs: ['--hide-scrollbars'] });
  await round(browser, 'theme blue');
  for (const look of ['light', 'dark']) await watch(browser, look);
  // Picked by hand in Settings; the next round's fresh browsers get it from the server.
  theme = 'violet';
  await open(browser, 'light', { ...screens.at(-1), then: (page) => page.getByRole('radio', { name: 'Violet', exact: true }).click() }, 'just picked violet');
  await sleep(1500);
  await round(browser, 'theme violet', screens.filter((s) => /^(inbox-with|red-area|habits|areas|settings)/.test(s.name)));
  await browser.close();
} finally {
  server.kill();
}
const order = pictures.map((p) => p[0]).filter((n, i, a) => a.indexOf(n) === i);
const place = (n) => screens.findIndex((s) => n.startsWith(s.name)) * 1000 + order.indexOf(n);
pictures.sort((a, b) => place(a[0]) - place(b[0]));
writeFileSync('look.html', `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>slate's color theme</title><style>body{font:14px system-ui;margin:24px;background:#888}figure{display:inline-block;margin:8px;vertical-align:top}img{max-width:min(700px,90vw);max-height:700px;display:block}</style>${pictures.map(([n, l, b]) => `<figure><figcaption>${n}, ${l}</figcaption><img src="data:image/png;base64,${b}"></figure>`).join('')}`);
console.log(`${pictures.length} pictures, ${bad} with something wrong`);
process.exitCode = bad ? 1 : 0;
