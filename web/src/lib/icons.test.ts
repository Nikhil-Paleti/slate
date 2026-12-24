// The home-screen icon and name: what iOS and the manifest read when slate
// is added to a phone or installed on a Mac. iOS fills any transparency in a
// touch icon with black, so the touch icon and the maskable one must have no
// alpha channel at all.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const file = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url));

/** Width, height and colour type from a PNG's IHDR chunk. */
function png(path: string) {
  const b = file(`public/${path}`);
  expect(b.subarray(1, 4).toString('latin1'), path).toBe('PNG');
  expect(b.subarray(12, 16).toString('latin1'), path).toBe('IHDR');
  return { width: b.readUInt32BE(16), height: b.readUInt32BE(20), colourType: b[25] };
}

const RGB = 2;

describe('home-screen icon', () => {
  it('index.html names slate and points iOS at the touch icon', () => {
    const html = file('index.html').toString('utf8');
    expect(html).toContain('<link rel="apple-touch-icon" href="/apple-touch-icon.png" />');
    expect(html).toContain('<link rel="icon" href="/favicon.svg" type="image/svg+xml" />');
    expect(html).toContain('<meta name="apple-mobile-web-app-title" content="slate" />');
    expect(html).toContain('<title>slate</title>');
  });

  it('the manifest names slate and lists the icons', () => {
    const manifest = JSON.parse(file('public/manifest.webmanifest').toString('utf8'));
    expect(manifest.name).toBe('slate');
    expect(manifest.short_name).toBe('slate');
    const icons = manifest.icons.map((i: { src: string; sizes: string; purpose?: string }) => [
      i.src,
      i.sizes,
      i.purpose ?? 'any',
    ]);
    expect(icons).toContainEqual(['/icon-192.png', '192x192', 'any']);
    expect(icons).toContainEqual(['/icon-512.png', '512x512', 'any']);
    expect(icons).toContainEqual(['/icon-maskable-512.png', '512x512', 'maskable']);
  });

  it('every icon is the size it claims', () => {
    for (const [path, size] of [
      ['apple-touch-icon.png', 180],
      ['icon-192.png', 192],
      ['icon-512.png', 512],
      ['icon-maskable-512.png', 512],
    ] as const) {
      const { width, height } = png(path);
      expect([width, height], path).toEqual([size, size]);
    }
  });

  it('the tab icon is the blue and orange logo, the app icon the one on a blue tile', () => {
    const fills = (name: string) =>
      [...file(`public/${name}`).toString('utf8').matchAll(/<(?:rect|path)[^>]* fill="(#\w+)"/g)].map((m) => m[1]);
    expect(fills('favicon.svg')).toEqual(['#2f74fa', '#fb9800']);
    expect(fills('icon.svg')).toEqual(['#2a6bf2', '#fff', '#b5d0ff']);
  });

  it('the touch icon and the maskable icon are solid, with no alpha', () => {
    expect(png('apple-touch-icon.png').colourType).toBe(RGB);
    expect(png('icon-maskable-512.png').colourType).toBe(RGB);
  });
});
