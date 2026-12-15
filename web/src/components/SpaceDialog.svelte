<script lang="ts">
  // Making a space: a name, and a short key that starts every task id in it
  // (GDN-12). The key follows the name as it's typed until he edits it.
  // Enter saves; the new space opens once it's made.
  import { Button, Dialog, TextField } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { KEY_HELP, createSpace, keyProblem, suggestKey } from '../lib/spaces';

  let { screen }: { screen: Screen } = $props();
  const replica = $derived(screen.session.replica);
  const spaces = $derived([...replica.spaces.values()]);

  let open = $state(true);
  let name = $state('');
  let key = $state('');
  /** He typed the key himself, so the name stops changing it. */
  let ownKey = $state(false);
  /** Errors show once he tries to save, not while he's still typing. */
  let tried = $state(false);

  const nameError = $derived(tried && !name.trim() ? 'Give the space a name.' : '');
  const keyError = $derived(tried ? keyProblem(key, spaces) : '');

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
    const id = createSpace(replica, name, key, spaces);
    if (!id) return;
    screen.ui.showSpace(id);
    open = false;
  }
</script>

<Dialog bind:open title="New space" size="sm" onclose={() => (screen.ui.newSpace = false)} onsubmit={save}>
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
      description={KEY_HELP}
      error={keyError || undefined}
      oninput={(e: Event & { currentTarget: HTMLInputElement }) => typedKey(e.currentTarget)}
    />
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>Cancel</Button>
    <Button variant="primary" type="submit">Create space</Button>
  {/snippet}
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-5);
  }
</style>
