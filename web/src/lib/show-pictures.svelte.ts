// Puts the pictures into Markdown drawn by renderMarkdown, which only names
// them by id. Until one is here its words show, with why it isn't.

import { getContext, setContext } from 'svelte';
import type { Attachment } from 'svelte/attachments';
import type { Pictures } from './pictures.svelte';

const KEY = Symbol('pictures');

/** Gives the components under this one the device's pictures. Call while a component sets up. */
export const providePictures = (pictures: Pictures): void => void setContext(KEY, pictures);

/** The device's pictures, or undefined where none were given. Call while a component sets up. */
export const usePictures = (): Pictures | undefined => getContext<Pictures | undefined>(KEY);

/** Fills in one picture, and keeps it right as more is known. Call where effects can run. */
export function fillIn(pictures: Pictures, img: HTMLImageElement, id: string, alt: string): void {
  const words = alt || 'Picture';
  $effect(() => pictures.want(id));
  $effect(() => {
    const s = pictures.shown.get(id);
    if (s?.state === 'here') {
      img.src = s.url;
      img.alt = alt;
      img.title = s.note ?? '';
    } else {
      img.removeAttribute('src');
      img.alt = s?.state === 'missing' ? `${words} (hasn't reached slate yet)` : s?.state === 'away' ? `${words} (shows once you're online)` : words;
    }
  });
}

/** Fills in the pictures of the `html` just drawn in this element. */
export function showPictures(pictures: Pictures | undefined, html: string): Attachment {
  return (node) => {
    if (!pictures || !html.includes('<img')) return;
    for (const img of node.querySelectorAll<HTMLImageElement>('img[data-file]')) fillIn(pictures, img, img.dataset.file!, img.alt);
  };
}
