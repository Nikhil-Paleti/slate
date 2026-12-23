<script lang="ts">
  // A topic's state and the areas it is in, under its title. Each area opens
  // its page, the main one says so when there are several, and Choose areas
  // changes them.
  import { Badge, Button } from 'mica';
  import { topicAreas } from '../lib/areas';
  import { topicClosed } from '../lib/closing';
  import { bringTopicBack, topicStates } from '../lib/topic-menus';
  import type { Screen } from '../lib/screen.svelte';
  import type { Project } from '../lib/types';
  import { PROJECT_STATUS_NAMES } from '../lib/view';
  import AreaIcon from './AreaIcon.svelte';
  import StateMenu from './StateMenu.svelte';

  let { screen, topic }: { screen: Screen; topic: Project } = $props();
  const ui = $derived(screen.ui);
  const areas = $derived(topicAreas(topic, screen.session.replica).filter((a) => a.state !== 'archived'));
</script>

<div class="topic-areas" role="group" aria-label="State and areas">
  <StateMenu
    state={PROJECT_STATUS_NAMES[topic.status]}
    items={topicStates(screen, topic)}
    onreopen={topicClosed(topic, screen.session.replica) ? () => bringTopicBack(screen, topic) : undefined}
  />
  {#each areas as area, n (area.id)}
    <Button variant="ghost" size="sm" onclick={() => ui.showInterest(area.id)}>
      {#snippet icon()}<AreaIcon {area} />{/snippet}
      {area.name}
    </Button>
    {#if n === 0 && areas.length > 1}<Badge variant="soft" size="sm">Main</Badge>{/if}
  {/each}
  <Button variant="ghost" size="sm" onclick={() => (ui.ask = { kind: 'topic-areas', id: topic.id })}>
    {areas.length ? 'Change areas' : 'Choose an area'}
  </Button>
</div>

<style>
  .topic-areas {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-1);
    /* A text button's words sit in from its edge: this lines them up with the title. */
    margin-left: calc(-1 * var(--mica-space-3));
  }
</style>
