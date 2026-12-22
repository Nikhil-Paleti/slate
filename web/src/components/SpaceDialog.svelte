<script lang="ts">
  // Making or renaming a space: a name, and a short key that starts every
  // task id in it (GDN-12). A new space's key follows the name as it's typed
  // until he edits it, and the space opens once it's made. Renaming fills in
  // what's there; the key stays put once the space has tasks, since their
  // ids use it. Enter saves.
  import { Button, Dialog, TextField } from 'mica';
  import { untrack } from 'svelte';
  import type { Screen } from '../lib/screen.svelte';
  import { KEY_HELP, createSpace, keyProblem, renameSpace, suggestKey, taskCount } from '../lib/spaces';

  let { screen, spaceId = null }: { screen: Screen; spaceId?: string | null } = $props();
  const replica = $derived(screen.session.replica);
  const spaces = $derived([...replica.spaces.values()]);
  const editing = $derived(spaceId ? replica.spaces.get(spaceId) : undefined);
  const keyLocked = $derived(!!editing && taskCount(replica, editing.id) > 0);

  let open = $state(true);
  // A rename starts from what's there.
  const start = untrack(() => (spaceId ? screen.session.replica.spaces.get(spaceId) : undefined));
  let name = $state(start?.name ?? '');
  let key = $state(start?.key ?? '');
  /** He typed the key himself (or it's a rename), so the name stops changing it. */
  let ownKey = $state(!!start);
  /** Errors show once he tries to save, not while he's still typing. */
  let tried = $state(false);

  const nameError = $derived(tried && !name.trim() ? 'Give the space a name.' : '');
  const keyError = $derived(tried ? keyProblem(key, spaces, editing?.id ?? null) : '');
  const keyHelp = $derived(
    keyLocked ? `Its tasks use ${editing?.key} in their ids, so the key stays as it is.` : KEY_HELP,
  );

  function typedName(v: string) {
    name = v;
    if (!ownKey) key = suggestKey(v, spaces);
  }

  function typedKey(input: HTMLInputElement) {
    ownKey = true;
    key = input.value.toUpperCase().replace(/[^A-Z0-9]/g, '');
    input.value = key;
  }

  function save() {
    tried = true;
    if (editing) {
      if (!renameSpace(replica, editing, name, keyLocked ? editing.key : key, spaces)) return;
    } else {
      const id = createSpace(replica, name, key, spaces);
      if (!id) return;
      // Made in Settings, it leaves him there, to set its hours or make another.
      const { settings } = screen.ui;
      screen.ui.showSpace(id);
      screen.ui.settings = settings;
    }
    open = false;
  }

  function close() {
    screen.ui.newSpace = false;
    screen.ui.renameSpace = null;
  }
</script>

<Dialog bind:open title={editing ? `Rename ${editing.name}` : 'New space'} size="sm" onclose={close} onsubmit={save}>
  <div class="fields">
    <TextField
      label="Name"
      value={name}
      placeholder="Garden"
      autofocus
      error={nameError || undefined}
      oninput={(e: Event & { currentTarget: HTMLInputElement }) => typedName(e.currentTarget.value)}
    />
    <TextField
      label="Key"
      mono
      value={key}
      maxlength={5}
      placeholder="GDN"
      disabled={keyLocked}
      description={keyHelp}
      error={keyError || undefined}
      oninput={(e: Event & { currentTarget: HTMLInputElement }) => typedKey(e.currentTarget)}
    />
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>Cancel</Button>
    <Button variant="primary" type="submit">{editing ? 'Save' : 'Create space'}</Button>
  {/snippet}
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-5);
  }
</style>
