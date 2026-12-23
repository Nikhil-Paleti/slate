/** Copies a task's own address, like https://slate.example/t/7k3m9x2q. */
export async function copyTaskLink(shortId: string): Promise<void> {
  await navigator.clipboard?.writeText(`${location.origin}/t/${shortId}`);
}
