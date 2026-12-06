<script lang="ts">
  // ⌘K: type to find any issue in any space by key or title, or to run a
  // command. ↵ opens or runs, ⌘↵ marks the issue done, ⌥↵ makes a new
  // issue from what's typed.
  import { setStatus } from '../lib/actions';
  import { commands, highlight, matches, searchIssues, type Command, type Found } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import { isClosed } from '../lib/view';
  import StatusIcon from './icons/StatusIcon.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let query = $state('');
  let at = $state(0);
  let input: HTMLInputElement | undefined = $state();
  $effect(() => input?.focus());

  type Item = { kind: 'issue'; found: Found } | { kind: 'command'; command: Command };

  const all = $derived(commands(screen, (text) => (ui.adding = text)));
  const items = $derived.by<Item[]>(() => {
    const q = query.trim();
    const cmds = all.filter((c) => !q || matches(c.label, q));
    const issues = searchIssues(replica.issues.values(), (i) => screen.key(i), q);
    return [
      ...issues.map((found) => ({ kind: 'issue' as const, found })),
      ...(q ? cmds.slice(0, 6) : cmds).map((command) => ({ kind: 'command' as const, command })),
    ];
  });

  $effect(() => {
    void query;
    at = 0;
  });

  // Keep the highlighted row in view.
  $effect(() => {
    document.querySelector(`.palette [data-at="${at}"]`)?.scrollIntoView?.({ block: 'nearest' });
  });

  function close() {
    ui.palette = false;
  }

  function run(item: Item | undefined, done = false) {
    if (!item) return;
    close();
    if (item.kind === 'command') {
      item.command.run();
      return;
    }
    const issue = item.found.issue;
    if (done) {
      if (!isClosed(issue)) {
        const was = issue.status;
        setStatus(replica, issue, 'done');
        ui.say(`${item.found.key} marked done`, () => setStatus(replica, issue, was));
      }
      return;
    }
    if (screen.space !== 'all' && issue.space_id && issue.space_id !== screen.space) ui.showSpace(issue.space_id);
    ui.selected = issue.id;
    ui.open = issue.id;
  }

  function onkeydown(e: KeyboardEvent) {
    const k = e.key;
    if (k === 'Escape') close();
    else if (k === 'ArrowDown' || (k === 'n' && e.ctrlKey)) at = Math.min(items.length - 1, at + 1);
    else if (k === 'ArrowUp' || (k === 'p' && e.ctrlKey)) at = Math.max(0, at - 1);
    else if (k === 'Enter' && e.altKey) {
      close();
      ui.adding = query.trim();
    } else if (k === 'Enter') run(items[at], e.metaKey || e.ctrlKey);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="back" role="presentation" onclick={close}></div>
<div class="palette glass" role="dialog" aria-label="Search or jump" tabindex="-1" {onkeydown}>
  <input
    bind:this={input}
    bind:value={query}
    placeholder="Search issues or type a command"
    aria-label="Search"
    aria-controls="palette-results"
    autocomplete="off"
    spellcheck="false"
  />
  <div class="results" id="palette-results" role="listbox">
    {#each items as item, i (item.kind === 'issue' ? item.found.issue.id : item.command.id)}
      <button
        type="button"
        role="option"
        aria-selected={i === at}
        data-at={i}
        class:at={i === at}
        onmouseenter={() => (at = i)}
        onclick={() => run(item)}
      >
        {#if item.kind === 'issue'}
          <StatusIcon status={item.found.issue.status} />
          <span class="key">{item.found.key}</span>
          <span class="title">
            {#each highlight(item.found.issue.title, query) as part, k (k)}
              {#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}
            {/each}
          </span>
        {:else}
          <span class="cmd" aria-hidden="true">›</span>
          <span class="title">{item.command.label}</span>
          {#if item.command.keys}<span class="kbd">{item.command.keys}</span>{/if}
        {/if}
      </button>
    {:else}
      <div class="empty">Nothing matches. ⌥↵ makes it a new issue.</div>
    {/each}
  </div>
  <div class="foot">
    <span><span class="kbd">↵</span> open</span>
    <span><span class="kbd">⌘↵</span> mark done</span>
    <span><span class="kbd">⌥↵</span> create issue</span>
    <span><span class="kbd">esc</span> close</span>
  </div>
</div>

<style>
  .back {
    position: fixed;
    inset: 0;
    background: var(--mica-scrim);
    z-index: 20;
  }

  .palette {
    position: fixed;
    top: 14%;
    left: 50%;
    transform: translateX(-50%);
    width: min(640px, calc(100vw - 24px));
    border-radius: var(--mica-radius-2xl);
    z-index: 21;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  input {
    border: 0;
    background: transparent;
    padding: 16px 18px;
    font: var(--mica-font-size-lg) / 1.3 var(--mica-font-sans);
    color: var(--mica-text);
    outline: none;
    border-bottom: 1px solid var(--mica-line);
  }

  .results {
    max-height: min(420px, 55vh);
    overflow-y: auto;
    padding: 6px;
  }

  button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border-radius: var(--mica-radius-md);
    font-size: var(--mica-font-size-md);
    text-align: left;
    color: var(--mica-text);
  }

  button.at {
    background: var(--mica-accent-soft);
  }

  .key {
    flex: none;
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
    font-variant-numeric: tabular-nums;
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  mark {
    background: none;
    color: var(--mica-accent);
    font-weight: 600;
  }

  .cmd {
    width: 16px;
    text-align: center;
    color: var(--mica-text-2);
  }

  .empty {
    padding: 14px 10px;
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .foot {
    display: flex;
    gap: 14px;
    padding: 8px 14px;
    border-top: 1px solid var(--mica-line);
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
  }
</style>
