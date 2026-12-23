<script lang="ts">
  // A topic's state and the spaces it is in, under its title. Each space opens
  // its page, the main one says so when there are several, and Choose spaces
  // changes them.
  import { Badge, Button } from 'mica';
  import { topicSpaces } from '../lib/space-items';
  import { topicClosed } from '../lib/closing';
  import { bringTopicBack, topicStates } from '../lib/topic-menus';
  import type { Screen } from '../lib/screen.svelte';
  import type { Topic } from '../lib/types';
  import { PROJECT_STATUS_NAMES } from '../lib/view';
  import SpaceIcon from './SpaceIcon.svelte';
  import StateMenu from './StateMenu.svelte';

  let { screen, topic }: { screen: Screen; topic: Topic } = $props();
  const ui = $derived(screen.ui);
  const spaces = $derived(topicSpaces(topic, screen.session.replica).filter((a) => a.state !== 'archived'));
</script>

<div class="topic-spaces" role="group" aria-label="State and spaces">
  <StateMenu
    state={PROJECT_STATUS_NAMES[topic.status]}
    items={topicStates(screen, topic)}
    onreopen={topicClosed(topic, screen.session.replica) ? () => bringTopicBack(screen, topic) : undefined}
  />
  {#each spaces as space, n (space.id)}
    <Button variant="ghost" size="sm" onclick={() => ui.showSpace(space.id)}>
      {#snippet icon()}<SpaceIcon {space} />{/snippet}
      {space.name}
    </Button>
    {#if n === 0 && spaces.length > 1}<Badge variant="soft" size="sm">Main</Badge>{/if}
  {/each}
  <Button variant="ghost" size="sm" onclick={() => (ui.ask = { kind: 'topic-spaces', id: topic.id })}>
    {spaces.length ? 'Change spaces' : 'Choose a space'}
  </Button>
</div>

<style>
  .topic-spaces {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-1);
    /* A text button's words sit in from its edge: this lines them up with the title. */
    margin-left: calc(-1 * var(--mica-space-3));
  }
</style>
