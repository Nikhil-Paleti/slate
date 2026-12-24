<script lang="ts">
  // Spaces with their open topics folded under them, below a heading that opens the
  // page with all of them. A topic in several spaces shows under each, says so
  // when pointed at. Dropped on another
  // space, it moves there from the one it was dragged from. The sidebar's last
  // section.
  import { untrack } from 'svelte';
  import { Button, DragHandle, Icon, ListDrag, Menu, NavItem, NavSection, type MenuItem } from 'mica';
  import '../lib/glyphs';
  import { closedStatus } from '../lib/archive';
  import { topicSpaces } from '../lib/space-items';
  import { THEME } from '../lib/color';
  import type { Screen } from '../lib/screen.svelte';
  import { dropTopic, topicDragId } from '../lib/topic-menus';
  import type { Space, Topic } from '../lib/types';
  import SpaceIcon from './SpaceIcon.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  /** Active spaces; the rest are on the Spaces page. */
  const spaces = $derived(screen.spaces.filter((i) => i.state === 'active'));
  /** The live spaces each topic here is in, the main one first. */
  const spacesOf = $derived(
    new Map(
      screen.topics.map((p) => [p.id, topicSpaces(p, screen.session.replica).filter((a) => a.state !== 'archived')]),
    ),
  );
  const topicsIn = (space: Space) =>
    screen.topics.filter((p) => !closedStatus(p.status) && spacesOf.get(p.id)!.some((a) => a.id === space.id));
  /** How many topics still need a space; a topic among them has no other row here. */
  const left = $derived(screen.unsortedTopics.length);
  /** The topic showing, highlighted under each of its spaces. */
  const current = $derived(ui.at === 'tasks' ? ui.topic : null);
  // Its main space opens so its row is in sight: only when the topic changes,
  // so he can still fold it away afterwards.
  $effect(() => {
    const id = current;
    untrack(() => {
      const [main, ...rest] = id ? (spacesOf.get(id) ?? []) : [];
      if (main && ![main, ...rest].some((a) => ui.unfolded.includes(a.id))) ui.unfold(main.id, true);
    });
  });
  /** Its space's page isn't in this list, so the heading, which opens all of them, stands in. */
  const elsewhere = $derived(ui.at === 'space' && !spaces.some((a) => a.id === ui.space));

  const add: MenuItem[] = [
    { label: 'New topic', onselect: () => ui.create('topic') },
    { label: 'New space', onselect: () => ui.create('space') },
  ];

  const alsoIn = (p: Topic, space: Space) =>
    `Also in ${spacesOf
      .get(p.id)!
      .filter((a) => a.id !== space.id)
      .map((a) => a.name)
      .join(' and ')}`;
</script>

{#snippet topicItem(topic: Topic, space: Space)}
  <NavItem
    label={topic.name}
    active={current === topic.id}
    onclick={() => ui.showTopic(topic.id)}
    dragId={topicDragId(space.id, topic.id)}
    title={spacesOf.get(topic.id)!.length > 1 ? `${topic.name}. ${alsoIn(topic, space)}` : topic.name}
  >
    {#snippet icon(active)}
      <Icon name="projects" size="xl" filled={active} color={THEME} />
    {/snippet}
    {#snippet handle()}<DragHandle reveal label="Move {topic.name} to another space" />{/snippet}
  </NavItem>
{/snippet}

{#snippet newButton()}
  <Menu label="New space or topic" items={add} align="end">
    {#snippet trigger(props)}
      <Button {...props as object} variant="ghost" size="sm" label="New space or topic">
        {#snippet icon()}<Icon name="plus" />{/snippet}
      </Button>
    {/snippet}
  </Menu>
{/snippet}

<ListDrag reorder={false} onmove={(move) => dropTopic(screen, move)}>
  <!-- Only in the wide menu: folded to icons, the menu button opens it out to them. -->
  <NavSection
    title="Spaces"
    secondary
    active={ui.at === 'spaces' || elsewhere}
    onclick={() => ui.showSpaces()}
    action={newButton}
  >
    {#if left}
      <NavItem
        label="{left} {left === 1 ? 'topic' : 'topics'} to sort"
        active={ui.at === 'sort'}
        onclick={() => ui.showSort()}
      >
        {#snippet icon(active)}<Icon name="projects" size="xl" filled={active} />{/snippet}
      </NavItem>
    {/if}
    {#each spaces as space (space.id)}
      {@const topics = topicsIn(space)}
      {@const row = { key: space.id, active: ui.at === 'space' && ui.space === space.id, onclick: () => ui.showSpace(space.id) }}
      {#if topics.length}
        <NavItem
          label={space.name}
          {...row}
          open={ui.unfolded.includes(space.id)}
          ontoggle={(shown) => ui.unfold(space.id, shown)}
          toggleLabel="Topics in {space.name}"
        >
          {#snippet icon(active)}<SpaceIcon {space} size="xl" filled={active} />{/snippet}
          {#each topics as topic (topic.id)}{@render topicItem(topic, space)}{/each}
        </NavItem>
      {:else}
        <NavItem label={space.name} {...row}>
          {#snippet icon(active)}<SpaceIcon {space} size="xl" filled={active} />{/snippet}
        </NavItem>
      {/if}
    {/each}
  </NavSection>
</ListDrag>
