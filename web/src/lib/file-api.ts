// Sending pictures to slate and getting them back. They go as they are, not
// as JSON, so they have calls of their own beside `Api`.

import { HttpError, SignedOut } from './api';

export interface FileApi {
  /** Sends a picture under its id. Sending one again is fine: the first stays. */
  send(id: string, name: string, blob: Blob): Promise<void>;
  /** The picture, or null when the server has none under this id. */
  get(id: string): Promise<Blob | null>;
}

export function fileApi(fetcher: typeof fetch = (...args) => fetch(...args), base = ''): FileApi {
  const ask = async (path: string, init: RequestInit = {}): Promise<Response> => {
    const res = await fetcher(`${base}/api/v2/files${path}`, {
      ...init,
      credentials: 'same-origin',
      // A redirect means the login service wants a sign-in; don't follow it here.
      redirect: 'manual',
      cache: 'no-store',
    });
    if (res.type === 'opaqueredirect' || res.status === 401 || (res.status >= 300 && res.status < 400)) throw new SignedOut();
    return res;
  };
  const refused = async (res: Response): Promise<HttpError> => {
    const body = (await res.json().catch(() => null)) as { error?: { message?: string } } | null;
    return new HttpError(res.status, body?.error?.message ?? `slate answered ${res.status}`);
  };
  return {
    async send(id, name, blob) {
      const q = new URLSearchParams({ id, name });
      const res = await ask(`?${q}`, { method: 'POST', body: blob, headers: { 'content-type': 'application/octet-stream' } });
      if (!res.ok) throw await refused(res);
      // A Wi-Fi sign-in page answers 200 too; only slate's own answer means it has the picture.
      if (!res.headers.get('content-type')?.includes('application/json')) throw new HttpError(502, "the answer was a web page, not slate's");
    },
    async get(id) {
      const res = await ask(`/${encodeURIComponent(id)}/content`);
      if (res.status === 404) return null;
      if (!res.ok) throw await refused(res);
      if (!res.headers.get('content-type')?.startsWith('image/')) throw new HttpError(502, "the answer wasn't a picture");
      return res.blob();
    },
  };
}
