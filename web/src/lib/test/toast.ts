// The newest toast mica's Toaster would show, for tests to read and undo.
import { toasts } from 'mica';

export function lastToast(): { text: string; undo?: () => void } | undefined {
  const t = toasts.at(-1);
  return t && { text: t.text, undo: t.action?.run };
}

/** Waits out a toast flying in or away (160ms): taking the app down during it is an error. */
export function toastSettled(): Promise<void> {
  return new Promise((done) => setTimeout(done, 200));
}
