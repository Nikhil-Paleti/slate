// Pictures every screen of the slate built in a checkout, on a fresh
// database: `node take.mjs <checkout>` writes out/<checkout>/*.png,
// and out/failed/*.png for a screen that didn't open.
// It fails if slate doesn't start or a screen can't be opened.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { chromium } from 'playwright';
import { screens } from './screens.mjs';

const dir = resolve(process.argv[2]);
const side = basename(dir);
const out = join('out', side);
const url = 'http://127.0.0.1:7879';
const { NOW, seed } = await import(join(dir, 'pictures/seed.mjs'));
mkdirSync(out, { recursive: true });

const looks = {
  light: { viewport: { width: 1440, height: 900 } },
  dark: { viewport: { width: 1440, height: 900 }, colorScheme: 'dark' },
  phone: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true },
};

/** slate, with its clock starting at NOW. */
async function start() {
  const db = join(mkdtempSync(join(tmpdir(), 'slate-')), 'slate.db');
  const clock = { LD_PRELOAD: '/usr/lib/x86_64-linux-gnu/faketime/libfaketimeMT.so.1', FAKETIME: `@${NOW}`, FAKETIME_DONT_FAKE_MONOTONIC: '1' };
  const env = { ...process.env, ...clock, TZ: 'UTC', RUST_LOG: 'warn', SLATE_DEV: 'sam', SLATE_DB: db, SLATE_ADDR: '127.0.0.1:7879' };
  const server = spawn(join(dir, 'slate'), { env, stdio: 'inherit' });
  for (let i = 0; i < 100; i++) {
    if (await fetch(`${url}/healthz`).then((r) => r.ok, () => false)) return server;
    await sleep(100);
  }
  throw new Error('slate did not start');
}

/** A picture once two in a row are the same, so nothing is still loading or moving. */
async function steady(page) {
  let last;
  for (let i = 0; i < 25; i++) {
    const now = await page.screenshot({ animations: 'disabled' });
    if (last?.equals(now)) return now;
    last = now;
    await sleep(200);
  }
  return last;
}

async function take(browser, look, { name, go, then, see }) {
  const context = await browser.newContext({ ...looks[look], timezoneId: 'UTC', locale: 'en-US', reducedMotion: 'reduce', serviceWorkers: 'block' });
  await context.clock.setFixedTime(new Date(`${NOW.replace(' ', 'T')}Z`));
  const page = await context.newPage();
  page.setDefaultTimeout(10_000);
  try {
    await page.goto(url);
    const [first, ...rest] = go;
    if (first) await page.getByLabel(look === 'phone' ? 'Tabs' : 'Sidebar', { exact: true }).getByText(first, { exact: true }).first().click();
    for (const text of rest) await page.locator('main').getByText(text, { exact: true }).first().click();
    await then?.(page);
    await page.getByText(see, { exact: true }).filter({ visible: true }).first().waitFor();
    await page.evaluate(() => document.fonts.ready);
    writeFileSync(join(out, `${name}-${look}.png`), await steady(page));
  } catch (e) {
    process.exitCode = 1;
    console.error(`${name}-${look} could not be opened: ${e.message}`);
    await page.screenshot({ path: `out/failed/${side}-${name}-${look}.png` }).catch(() => {});
  }
  await context.close();
}

const server = await start();
try {
  await seed(url);
  // The real scroll bars show, as they do in a browser.
  const browser = await chromium.launch({ ignoreDefaultArgs: ['--hide-scrollbars'] });
  await Promise.all(
    Object.keys(looks).map(async (look) => {
      for (const screen of screens) if (look !== 'phone' || screen.phone !== false) await take(browser, look, screen);
    }),
  );
  await browser.close();
} finally {
  server.kill();
}
