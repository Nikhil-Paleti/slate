<script lang="ts">
  // ⌘K: type to find any issue in any space by key or title, or to run a
  // command. ↵ opens or runs, ⌘↵ marks the issue done, ⌥↵ makes a new
  // issue from what's typed.
  import { CommandPalette, StatusIcon, type Command } from 'mica';
  import { setStatus } from '../lib/actions';
  import { commands, searchIssues } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import { isClosed } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let query = $state('');

  const found = $derived(searchIssues(replica.issues.values(), (i) => screen.key(i), query));
  /** The issue behind each issue row, for its status icon. */
  const byId = $derived(new Map(found.map((f) => [`issue-${f.issue.id}`, f.issue])));
  const all = $derived<Command[]>([
    // slate's own search decides which issues match; the query in their
    // keywords keeps the palette's letter-by-letter filter from dropping them.
    ...found.map(({ issue, key }) => ({
      id: `issue-${issue.id}`,
      label: issue.title || 'Untitled',
      detail: key,
      keywords: `${key} ${query}`,
      group: 'Issues',
      run: () => open(issue),
    })),
    ...commands(screen, (text) => (ui.adding = text)),
  ]);

  function open(issue: Issue) {
    if (screen.space !== 'all' && issue.space_id && issue.space_id !== screen.space) ui.showSpace(issue.space_id);
    ui.selected = issue.id;
    ui.open = issue.id;
  }

  /** The issue the highlighted row stands for, read from its key. */
  function highlighted(input: HTMLInputElement): Issue | undefined {
    const row = document.getElementById(input.getAttribute('aria-activedescendant') ?? '');
    const key = row?.querySelector('.detail')?.textContent?.trim();
    return key ? screen.findByKey(key) : undefined;
  }

  // The palette runs the highlighted row on ↵; ⌘↵ and ⌥↵ are slate's own.
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Enter' || !(e.target instanceof HTMLInputElement)) return;
    if (e.altKey) {
      const text = query.trim();
      ui.palette = false;
      ui.adding = text;
    } else if (e.metaKey || e.ctrlKey) {
      const issue = highlighted(e.target);
      if (!issue) return;
      ui.palette = false;
      if (!isClosed(issue)) {
        const was = issue.status;
        setStatus(replica, issue, 'done');
        ui.say(`${screen.key(issue)} marked done`, () => setStatus(replica, issue, was));
      }
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="palette" onkeydowncapture={onkeydown}>
  <CommandPalette
    bind:open={() => ui.palette, (v) => (ui.palette = v)}
    bind:query
    commands={all}
    groups={['Issues', 'Create', 'Go to', 'Habits', 'View', 'Settings']}
    label="Search or jump"
    placeholder="Search issues or type a command"
    emptyText="Nothing matches. ⌥↵ makes it a new issue."
  >
    {#snippet icon(command)}
      {@const issue = byId.get(command.id)}
      {#if issue}<StatusIcon status={issue.status} />{/if}
    {/snippet}
  </CommandPalette>
</div>

<style>
  .palette {
    display: contents;
  }
</style>
