<script lang="ts">
  // Settings: whether this device keeps a copy, the sync state, and sign
  // out. Signing out wipes the device's copy before going to tessera.
  import { Button, Dialog } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { ago } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const session = $derived(screen.session);
  const sync = $derived(session.sync);
  const host = typeof location === 'undefined' ? 'slate' : location.host;

  let open = $state(true);
  let confirming = $state(false);
  let busy = $state(false);

  const status = $derived(
    {
      connecting: 'Connecting…',
      online: sync.syncedAt ? `Synced to ${host} ${ago(sync.syncedAt, screen.now.getTime())} ago` : `Synced to ${host}`,
      offline: "Offline. Changes made here wait until it's back.",
      'signed-out': 'Signing you in again…',
    }[sync.connection],
  );

  function close() {
    ui.settings = false;
  }

  let held = $state(0);

  async function keepCopy(on: boolean, input: HTMLInputElement) {
    busy = true;
    held = 0;
    if (!(await session.setOnlineOnly(!on))) {
      // Turning the copy off now would lose changes that haven't synced.
      held = session.unsynced;
      input.checked = true;
      busy = false;
    }
  }

  async function signOut() {
    busy = true;
    await session.signOut();
  }
</script>

<Dialog bind:open title="Settings" size="sm" onclose={close}>
  <section>
    <label class="row">
      <span class="text">
        <span class="name">Keep a copy on this device</span>
        <span class="note">
          Opens instantly and works offline. Off keeps nothing here and loads everything each time. Changing it reloads
          slate.
        </span>
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={!session.onlineOnly}
        disabled={busy}
        onchange={(e) => keepCopy(e.currentTarget.checked, e.currentTarget)}
      />
    </label>
    {#if held}
      <p class="warn" role="alert">
        {held === 1 ? '1 change hasn’t' : `${held} changes haven’t`} synced yet, so the copy stays on for now. Try again
        once you're online.
      </p>
    {/if}
    <div class="row">
      <span class="text">
        <span class="name">Sync</span>
        <span class="note" role="status">{status}</span>
      </span>
    </div>
  </section>

  <section class="out">
    {#if !confirming}
      <Button variant="danger" onclick={() => (confirming = true)}>Sign out</Button>
    {:else}
      <p class="warn">
        This wipes slate's copy on this device, then signs you out with tessera.
        {#if session.unsynced}
          {session.unsynced === 1 ? '1 change hasn’t' : `${session.unsynced} changes haven’t`} synced yet{sync.connection ===
          'online'
            ? ' and will be sent first.'
            : ' and will be lost.'}
        {/if}
      </p>
      <div class="pair">
        <Button onclick={() => (confirming = false)}>Cancel</Button>
        <Button variant="danger" loading={busy} onclick={signOut}>Sign out and wipe</Button>
      </div>
    {/if}
  </section>

  {#snippet footer()}
    <Button variant="primary" onclick={() => (open = false)}>Done</Button>
  {/snippet}
</Dialog>

<style>
  section {
    border-radius: var(--mica-radius-xl);
    background: var(--mica-raised);
    box-shadow: inset 0 0 0 1px var(--mica-line);
    padding: 4px 14px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
  }

  .row + .row {
    border-top: 1px solid var(--mica-line);
  }

  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .name {
    font-size: var(--mica-font-size-md);
    font-weight: 500;
  }

  .note,
  .warn {
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  input[type='checkbox'] {
    appearance: none;
    flex: none;
    width: 42px;
    height: 26px;
    border-radius: 13px;
    background: var(--mica-gray-5);
    position: relative;
    transition: background var(--mica-duration-fast) var(--mica-ease);
  }

  input[type='checkbox']::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--mica-on-accent);
    box-shadow: var(--mica-shadow-sm);
    transition: transform var(--mica-duration-fast) var(--mica-ease);
  }

  input[type='checkbox']:checked {
    background: var(--mica-ok);
  }

  input[type='checkbox']:checked::after {
    transform: translateX(16px);
  }

  .warn {
    margin: 10px 0 4px;
  }

  .out {
    padding: 12px 14px;
  }

  section + section {
    margin-top: 10px;
  }

  .pair {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

</style>
