<script lang="ts">
  // Closed spaces and topics at the foot of a page, folded: spaces first, then
  // topics, the last one closed on top. A row opens it, still with everything
  // in it. Reopen brings it back; a topic that closed with its space comes
  // back with the space. On a space's own page a topic names only its others.
  import { Button, Icon, ListGroup, ListRow, Menu, type MenuItem } from 'mica';
  import { topicSpaces } from '../lib/space-items';
  import { topicClosedAt } from '../lib/closing';
  import type { Screen } from '../lib/screen.svelte';
  import { spaceMenu, bringSpaceBack, bringTopicBack, topicMenu } from '../lib/topic-menus';
  import type { Space, Topic } from '../lib/types';
  import { dayLabel } from '../lib/view';
  import SpaceIcon from './SpaceIcon.svelte';

  let {
    screen,
    title = 'Closed',
    spaces = [],
    topics,
    here,
  }: { screen: Screen; title?: string; spaces?: Space[]; topics: Topic[]; here?: Space } = $props();
  const ui = $derived(screen.ui);
  let collapsed = $state(true);

  const count = $derived(spaces.length + topics.length);
  const shown = $derived([...topics].sort((a, b) => (topicClosedAt(b) ?? 0) - (topicClosedAt(a) ?? 0)));
  const names = (p: Topic, but?: Space) =>
    topicSpaces(p, screen.session.replica)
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
    {#each spaces as space (space.id)}
      <ListRow muted onclick={() => ui.showSpace(space.id)}>
        {#snippet leading()}<SpaceIcon {space} />{/snippet}
        <span class="name">{space.name}</span>
        {#snippet description()}Space{space.why ? ` · ${space.why}` : ''}{/snippet}
        {#snippet end()}{@render actions(space.name, spaceMenu(screen, space), () => bringSpaceBack(screen, space))}{/snippet}
      </ListRow>
    {/each}
    {#each shown as topic (topic.id)}
      {@const at = topicClosedAt(topic)}
      {@const homes = names(topic, here)}
      <ListRow muted onclick={() => ui.showTopic(topic.id)}>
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
