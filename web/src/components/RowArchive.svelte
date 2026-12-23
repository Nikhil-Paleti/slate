<script lang="ts">
  // Archive on a row or a card, there while the pointer or the keyboard is
  // on it. A touch screen has no hover, so there
  // it's left out, and the button is at the top of the open task.
  import { Button, Icon } from 'mica';
  import { archive } from '../lib/put-away';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import { titleOf } from '../lib/names';

  let { screen, task }: { screen: Screen; task: Task } = $props();
</script>

{#if task.archived_at == null}
  <span class="put">
    <Button
      variant="ghost"
      size="sm"
      class="mica-reveal"
      label="Archive {titleOf(task)}"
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
  .put {
    display: inline-flex;
  }

  /* mica shows a hidden action at all times on touch, which would crowd every row. */
  @media (hover: none) {
    .put {
      display: none;
    }
  }
</style>
