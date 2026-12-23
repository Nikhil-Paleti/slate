<script lang="ts">
  // How many of a card's links go to work that isn't on this canvas. Pressing
  // it shows that work: open one, or put it here beside the card. On the card
  // it takes only its own press, so the rest of the card still picks and drags.
  import { Button, Icon, ListRow, Popover, StatusIcon } from 'mica';
  import type { OffLink } from '../lib/canvas';
  import { ROLE_NAMES } from '../lib/links';
  import type { Screen } from '../lib/screen.svelte';
  import { taskArchived } from '../lib/archive';
  import { isNote, type Task } from '../lib/types';

  let {
    screen,
    links,
    onopen,
    onput,
    card = false,
  }: {
    screen: Screen;
    links: readonly OffLink[];
    onopen: (id: string) => void;
    /** Puts it on this canvas, beside the card. */
    onput: (task: Task) => void;
    /** On the card itself: the number alone. Tab passes over it, since the bar for a picked card has it too. */
    card?: boolean;
  } = $props();
  const words = $derived(`${links.length} ${links.length === 1 ? 'link' : 'links'} off this canvas`);
  const mine = (e: Event) => {
    if (card) e.stopPropagation();
  };
</script>

<span
  class="off-links"
  class:card
  role="presentation"
  onpointerdown={mine}
  onclick={mine}
  ondblclick={mine}
  onkeydown={mine}
>
  <Popover label={words} width="md">
    {#snippet trigger(props)}
      <Button {...props as object} size="sm" variant="ghost" title={words} label={card ? words : undefined} tabindex={card ? -1 : undefined}>
        {#snippet icon()}<Icon name="link" />{/snippet}
        {card ? links.length : words}
      </Button>
    {/snippet}
    {#snippet children({ close })}
      <ul>
        {#each links as { other, roles } (other.id)}
          <ListRow size="sm" onclick={() => (close(), onopen(other.id))}>
            {#snippet leading()}
              {#if isNote(other)}<Icon name="note" size="lg" />{:else}<StatusIcon status={other.status!} />{/if}
            {/snippet}
            {other.title || 'Untitled'}
            {#snippet description()}{roles.map((x) => ROLE_NAMES[x]).join(', ')} {screen.key(other)}{/snippet}
            {#snippet end()}
              {#if !taskArchived(other, screen.session.replica)}
                <Button size="sm" variant="ghost" label="Put {other.title || 'Untitled'} on this canvas" onclick={() => (close(), onput(other))}>
                  Put here
                </Button>
              {/if}
            {/snippet}
          </ListRow>
        {/each}
      </ul>
    {/snippet}
  </Popover>
</span>

<style>
  .off-links {
    display: inline-flex;
  }

  /* On a card, the number lines up with the title and adds no more than its line. */
  .off-links.card {
    margin: calc(-1 * var(--mica-space-1)) calc(-1 * var(--mica-space-3));
  }

  /* The popover has an edge of its own, so its rows go without a fill. */
  ul {
    --mica-list-item-container: transparent;
    list-style: none;
    margin: 0;
    padding: 0;
  }
</style>
