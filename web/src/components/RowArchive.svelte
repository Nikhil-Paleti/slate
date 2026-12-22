<script lang="ts">
  // Archive on a row or a card, there while the pointer or the keyboard is
  // on it, like the timer beside it. A touch screen has no hover, so there
  // it's left out, and the button is at the top of the open task.
  import { Button, Icon } from 'mica';
  import { archive } from '../lib/put-away';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';

  let { screen, task }: { screen: Screen; task: Task } = $props();
</script>

{#if task.archived_at == null}
  <span class="put">
    <Button
      variant="ghost"
      size="sm"
      label="Archive {screen.key(task)}"
      title="Archive (E)"
      onclick={(e: MouseEvent) => {
        // Not a press on the row, which would open it.
        e.stopPropagation();
        archive(screen, [task]);
      }}
    >
      {#snippet icon()}<Icon name="archive" />{/snippet}
    </Button>
  </span>
{/if}

<style>
  /* mica's timer hides itself this way; its Button can't yet. */
  .put {
    display: inline-flex;
    opacity: 0;
  }

  :global(.mica-reveal-scope:hover) .put,
  :global(.mica-reveal-scope:focus-within) .put {
    opacity: 1;
  }

  @media (hover: none) {
    .put {
      display: none;
    }
  }
</style>
