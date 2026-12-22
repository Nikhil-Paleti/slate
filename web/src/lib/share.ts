/** Copies a task's own address, like https://slate.example/t/WRK-41. */
export async function copyTaskLink(key: string): Promise<void> {
  await navigator.clipboard?.writeText(`${location.origin}/t/${key}`);
}
