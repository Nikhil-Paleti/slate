<script lang="ts">
  // A project's or an interest's pinned links, as a row of chips at the top
  // of its page. Each opens in a new tab; its x unpins it (the note stays).
  import { LinkChip } from 'mica';
  import { notesOf, pinNote, type NoteOwner } from '../lib/notes';
  import type { Screen } from '../lib/screen.svelte';

  let { screen, owner }: { screen: Screen; owner: NoteOwner } = $props();
  const replica = $derived(screen.session.replica);
  const pinned = $derived(notesOf(replica.notes.values(), owner).filter((n) => n.pinned && n.url));
</script>

{#if pinned.length}
  <nav class="pinned" aria-label="Pinned links">
    {#each pinned as n (n.id)}
      <LinkChip href={n.url} label={n.text} labels={{ remove: (name) => `Unpin ${name}` }} onremove={() => pinNote(replica, n, false)} />
    {/each}
  </nav>
{/if}

<style>
  .pinned {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-2);
  }
</style>
