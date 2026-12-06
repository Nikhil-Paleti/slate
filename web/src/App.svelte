<script lang="ts">
  // The app shell. For now it opens the device copy and shows that sync
  // works; the screens come in the next PRs.
  import { Session } from './lib/session.svelte';

  const session = new Session();
  void session.open();

  const issues = $derived([...session.replica.issues.values()].filter((i) => !i.deleted));
  const open = $derived(issues.filter((i) => i.status !== 'done' && i.status !== 'canceled').length);
  const label = $derived(
    {
      connecting: 'Connecting…',
      online: 'Synced to slate.nikhilpaleti.com',
      offline: 'Offline. Changes are saved here and sent later.',
      'signed-out': 'Signing you in again…',
    }[session.sync.connection],
  );
</script>

<div class="window glass">
  <main>
    <h1>slate</h1>
    {#if session.loaded}
      <p>{open} open {open === 1 ? 'issue' : 'issues'}</p>
    {:else}
      <p>Loading your issues…</p>
    {/if}
    <p class="sync" class:online={session.sync.connection === 'online'}>{label}</p>
    {#each session.problems as problem, i (i)}
      <p class="problem">{problem}</p>
    {/each}
  </main>
</div>

<style>
  .window {
    position: fixed;
    inset: var(--window-inset);
    border-radius: var(--radius-window);
    overflow: hidden;
    display: grid;
    place-items: center;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: var(--text-title);
    letter-spacing: -0.01em;
  }

  p {
    color: var(--sub);
  }

  .sync::before {
    content: '';
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--fill2);
  }

  .sync.online::before {
    background: var(--green);
  }

  .problem {
    color: var(--urgent);
  }
</style>
