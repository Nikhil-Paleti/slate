/** Copies a task's own address, like https://slate.example/t/7k3m9x2q. */
export async function copyTaskLink(shortId: string): Promise<void> {
  await navigator.clipboard?.writeText(`${location.origin}/t/${shortId}`);
}

/** Copies a task's id, to give to an agent or the `slate` command. */
export async function copyId(id: string): Promise<void> {
  await navigator.clipboard?.writeText(id);
}
