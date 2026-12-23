// Temporary: where same-code pictures differ.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { chromium } from 'playwright';
const [a, b] = process.argv.slice(2);
const browser = await chromium.launch(); const page = await browser.newPage();
let n = 0;
for (const f of readdirSync(`out/${a}`)) {
  if (!existsSync(`out/${b}/${f}`)) continue;
  const [x, y] = [a, b].map((s) => readFileSync(`out/${s}/${f}`));
  if (x.equals(y)) continue;
  n++;
  console.log(`DIFF ${a}/${b} ${f}`, await page.evaluate(async ([x, y]) => {
    const px = async (s) => { const i = new Image(); i.src = 'data:image/png;base64,' + s; await i.decode(); const c = document.createElement('canvas'); c.width = i.width; c.height = i.height; const g = c.getContext('2d'); g.drawImage(i, 0, 0); return g.getImageData(0, 0, i.width, i.height); };
    const [p, q] = [await px(x), await px(y)]; let [l, t, r, d, count, max] = [1e9, 1e9, -1, -1, 0, 0];
    for (let i = 0; i < p.data.length; i += 4) { const e = Math.max(...[0, 1, 2].map((k) => Math.abs(p.data[i + k] - q.data[i + k]))); if (!e) continue; count++; max = Math.max(max, e); const X = (i / 4) % p.width, Y = Math.floor(i / 4 / p.width); l = Math.min(l, X); r = Math.max(r, X); t = Math.min(t, Y); d = Math.max(d, Y); }
    return JSON.stringify({ box: [l, t, r, d], count, max });
  }, [x.toString('base64'), y.toString('base64')]));
}
console.log(`DIFF total ${a}/${b}: ${n}`); await browser.close();
