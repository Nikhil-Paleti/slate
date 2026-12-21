// The newest toast mica's Toaster would show, for tests to read and undo.
import { toasts } from 'mica';

export function lastToast(): { text: string; undo?: () => void } | undefined {
  const t = toasts.at(-1);
  return t && { text: t.text, undo: t.action?.run };
}
