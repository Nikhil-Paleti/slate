// Compares out/before with out/after: writes pictures.html, with each
// screen's two pictures side by side, and prints which screens changed.
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { PNG } from 'pngjs';

const read = (side, name) => (existsSync(`out/${side}/${name}`) ? readFileSync(`out/${side}/${name}`) : undefined);
const names = [...new Set(['before', 'after'].flatMap((side) => (existsSync(`out/${side}`) ? readdirSync(`out/${side}`) : [])))].sort();
/** The browser draws a few edge pixels a shade off from run to run; anything more is a change. */
function alike(a, b) {
  if (!a || !b || a.equals(b)) return !!a && !!b;
  const [x, y] = [PNG.sync.read(a), PNG.sync.read(b)];
  if (x.width !== y.width || x.height !== y.height) return false;
  const off = x.data.map((v, i) => Math.abs(v - y.data[i])).filter((d) => d > 0);
  return off.length < 500 && off.every((d) => d <= 8);
}

const pictures = names.map((file) => ({ name: file.replace('.png', ''), before: read('before', file), after: read('after', file) }));
const changed = pictures.filter((p) => !alike(p.before, p.after));
const same = pictures.filter((p) => !changed.includes(p));

const img = (png) => (png ? `<img src="data:image/png;base64,${png.toString('base64')}">` : '<p>No picture</p>');
const pair = (p) => `<h2>${p.name}</h2><div class="pair"><figure>Before${img(p.before)}</figure><figure>After${img(p.after)}</figure></div>`;
const one = (p) => `<h2>${p.name}</h2>${img(p.after)}`;
const title = `${changed.length} of ${pictures.length} pictures changed`;

writeFileSync(
  'pictures.html',
  `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>${title}</title>
<style>
  :root { color-scheme: light dark; font: 15px system-ui; }
  body { margin: 24px; }
  h2 { font-size: 16px; margin: 32px 0 8px; }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
  figure { margin: 0; }
  img { display: block; max-width: 100%; max-height: 90vh; margin-top: 6px; border: 1px solid #8886; }
</style>
<h1>${title}</h1>
${changed.map(pair).join('\n')}
<details><summary>${same.length} look the same</summary>${same.map(one).join('\n')}</details>
`,
);
console.log(`### ${title}\n\n${changed.map((p) => `- ${p.name}${p.before ? '' : ' (new)'}${p.after ? '' : ' (gone)'}`).join('\n')}`);
