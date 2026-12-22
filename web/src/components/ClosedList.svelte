<script lang="ts">
  // Closed areas and topics at the foot of a page, folded: areas first, then
  // topics, the last one closed on top. A row opens it, still with everything
  // in it. Reopen brings it back; a topic that closed with its area comes
  // back with the area. On an area's own page a topic names only its others.
  import { Button, Icon, ListGroup, ListRow, Menu, type MenuItem } from 'mica';
  import { topicAreas } from '../lib/areas';
  import { topicClosedAt } from '../lib/closing';
  import type { Screen } from '../lib/screen.svelte';
  import { areaMenu, bringAreaBack, bringTopicBack, topicMenu } from '../lib/topic-menus';
  import type { Interest, Project } from '../lib/types';
  import { dayLabel } from '../lib/view';
  import AreaIcon from './AreaIcon.svelte';

  let {
    screen,
    title = 'Closed',
    areas = [],
    topics,
    here,
  }: { screen: Screen; title?: string; areas?: Interest[]; topics: Project[]; here?: Interest } = $props();
  const ui = $derived(screen.ui);
  let collapsed = $state(true);

  const count = $derived(areas.length + topics.length);
  const shown = $derived([...topics].sort((a, b) => (topicClosedAt(b) ?? 0) - (topicClosedAt(a) ?? 0)));
  const names = (p: Project, but?: Interest) =>
    topicAreas(p, screen.session.replica)
      .filter((a) => a.id !== but?.id)
      .map((a) => a.name)
      .join(' and ');
</script>

{#snippet actions(name: string, items: MenuItem[], reopen: (() => void) | null)}
  {#if reopen}
    <Button variant="ghost" size="sm" onclick={(e: MouseEvent) => (e.stopPropagation(), reopen())}>Reopen</Button>
  {/if}
  <Menu label="Actions for {name}" {items} align="end">
    {#snippet trigger(props)}
      <Button {...props as object} variant="ghost" size="sm" label="More for {name}">
        {#snippet icon()}<Icon name="more" />{/snippet}
      </Button>
    {/snippet}
  </Menu>
{/snippet}

{#if count}
  <ListGroup {title} {count} bind:collapsed>
    {#each areas as area (area.id)}
      <ListRow muted onclick={() => ui.showInterest(area.id)}>
        {#snippet leading()}<AreaIcon {area} />{/snippet}
        <span class="name">{area.name}</span>
        {#snippet description()}Area{area.why ? ` · ${area.why}` : ''}{/snippet}
        {#snippet end()}{@render actions(area.name, areaMenu(screen, area), () => bringAreaBack(screen, area))}{/snippet}
      </ListRow>
    {/each}
    {#each shown as topic (topic.id)}
      {@const at = topicClosedAt(topic)}
      {@const homes = names(topic, here)}
      <ListRow muted onclick={() => ui.showProject(topic.id)}>
        {#snippet leading()}<Icon name="projects" size="lg" />{/snippet}
        <span class="name">{topic.name}</span>
        {#snippet description()}
          {#if at === null}Closed with {names(topic)}{:else}Closed {dayLabel(at, screen.now)}{homes ? ` · ${here ? 'Also in' : 'In'} ${homes}` : ''}{/if}
        {/snippet}
        {#snippet end()}
          {@render actions(topic.name, topicMenu(screen, topic), at === null ? null : () => bringTopicBack(screen, topic))}
        {/snippet}
      </ListRow>
    {/each}
  </ListGroup>
{/if}

<style>
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
