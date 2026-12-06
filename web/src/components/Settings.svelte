<script lang="ts">
  // Settings: whether this device keeps a copy, the sync state, and sign
  // out. Signing out wipes the device's copy before going to tessera.
  import type { Screen } from '../lib/screen.svelte';
  import { ago } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const session = $derived(screen.session);
  const sync = $derived(session.sync);
  const host = typeof location === 'undefined' ? 'slate' : location.host;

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

<div class="back" role="presentation" onclick={close}></div>
<div
  class="sheet glass"
  role="dialog"
  aria-label="Settings"
  tabindex="-1"
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      close();
    }
  }}
>
  <header>
    <h2>Settings</h2>
    <button type="button" class="done" onclick={close}>Done</button>
  </header>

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

  <section>
    {#if !confirming}
      <button type="button" class="out" onclick={() => (confirming = true)}>Sign out</button>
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
        <button type="button" onclick={() => (confirming = false)}>Cancel</button>
        <button type="button" class="out" disabled={busy} onclick={signOut}>Sign out and wipe</button>
      </div>
    {/if}
  </section>
</div>

<style>
  .back {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    z-index: 20;
  }

  .sheet {
    position: fixed;
    top: 14%;
    left: 50%;
    transform: translateX(-50%);
    width: min(460px, calc(100vw - 24px));
    padding: 6px 16px 16px;
    border-radius: var(--radius-panel);
    z-index: 21;
    outline: none;
  }

  header {
    display: flex;
    align-items: center;
    padding: 8px 0;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .done {
    color: var(--blue);
    font-weight: 600;
    font-size: var(--text);
  }

  section {
    margin-top: 10px;
    border-radius: var(--radius-box);
    background: var(--solid);
    box-shadow: inset 0 0 0 1px var(--line);
    padding: 4px 14px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
  }

  .row + .row {
    border-top: 1px solid var(--line);
  }

  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .name {
    font-size: var(--text);
    font-weight: 500;
  }

  .note,
  .warn {
    font-size: var(--text-sm);
    color: var(--sub);
  }

  input[type='checkbox'] {
    appearance: none;
    flex: none;
    width: 42px;
    height: 26px;
    border-radius: 13px;
    background: var(--fill2);
    position: relative;
    transition: background var(--fast) var(--ease);
  }

  input[type='checkbox']::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
    transition: transform var(--fast) var(--ease);
  }

  input[type='checkbox']:checked {
    background: var(--green);
  }

  input[type='checkbox']:checked::after {
    transform: translateX(16px);
  }

  .out {
    width: 100%;
    padding: 10px 0;
    color: var(--red);
    font-weight: 500;
    font-size: var(--text);
  }

  .warn {
    margin: 10px 0 4px;
  }

  .pair {
    display: flex;
    gap: 8px;
  }

  .pair button {
    flex: 1;
    padding: 10px 0;
    font-size: var(--text);
    font-weight: 500;
  }
</style>
