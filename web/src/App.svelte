<script lang="ts">
  // The app window: sidebar on the left, the issue list beside it.
  import IssueList from './components/IssueList.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import { isTyping, moveSelection, plain } from './lib/keys';
  import { Screen } from './lib/screen.svelte';
  import { Session } from './lib/session.svelte';
  import { Ui } from './lib/ui.svelte';

  const session = new Session();
  const ui = new Ui();
  const screen = new Screen(session, ui);
  void session.open();

  $effect(() => screen.tick());

  // Keep the selected row in view as J and K move it.
  $effect(() => {
    const id = ui.selected;
    if (!id) return;
    document.querySelector(`[data-issue="${CSS.escape(id)}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  function onkeydown(e: KeyboardEvent) {
    if (isTyping(e) || !plain(e) || e.defaultPrevented) return;
    const key = e.key;
    if (key === 'j' || key === 'ArrowDown' || key === 'k' || key === 'ArrowUp') {
      const step = key === 'j' || key === 'ArrowDown' ? 1 : -1;
      ui.selected = moveSelection(screen.order, ui.selected, step);
      e.preventDefault();
    } else if (key === 'Enter' && ui.selected) {
      ui.open = ui.selected;
      e.preventDefault();
    } else if (key === 'Escape' && ui.open) {
      ui.open = null;
    } else if (/^[1-9]$/.test(key)) {
      const n = Number(key) - 1;
      const space = screen.spaces[n];
      if (space) ui.showSpace(space.id);
      else if (n === screen.spaces.length) ui.showSpace('all');
      else return;
      e.preventDefault();
    }
  }

  // Shown until the screens that use them arrive.
  const problems = $derived(session.problems);
</script>

<svelte:window {onkeydown} />

<div class="window glass">
  <Sidebar {screen} />
  <IssueList {screen} />
</div>

{#if problems.length}
  <div class="problems glass" role="alert">
    {#each problems as problem, i (i)}<p>{problem}</p>{/each}
    <button type="button" onclick={() => (session.problems = [])}>Dismiss</button>
  </div>
{/if}

<style>
  .window {
    position: fixed;
    inset: var(--window-inset);
    border-radius: var(--radius-window);
    overflow: hidden;
    display: flex;
  }

  @media (max-width: 760px) {
    .window {
      inset: 0;
      border-radius: 0;
    }

    .window > :global(aside) {
      display: none;
    }
  }

  .problems {
    position: fixed;
    right: calc(var(--window-inset) + 16px);
    bottom: calc(var(--window-inset) + 16px);
    max-width: 360px;
    padding: 12px 14px;
    border-radius: var(--radius-box);
    font-size: var(--text-sm);
  }

  .problems p {
    margin: 0 0 8px;
    color: var(--urgent);
  }

  .problems button {
    color: var(--blue);
    font-weight: 500;
  }
</style>
