<script lang="ts">
  // Areas with their topics folded under them, below a heading that opens the
  // page with all of them. A topic in several areas shows under each, with a
  // mark that says so, and wears its main area's color. Dropped on another
  // area, it moves there from the one it was dragged from. The sidebar's last
  // section.
  import { untrack } from 'svelte';
  import { Button, DragHandle, Icon, ListDrag, Menu, NavItem, NavSection, type MenuItem } from 'mica';
  import '../lib/glyphs';
  import { topicAreas } from '../lib/areas';
  import { projectHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { dropTopic, topicDragId } from '../lib/topic-menus';
  import type { Interest, Project } from '../lib/types';
  import AreaIcon from './AreaIcon.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  /** Active areas in the space showing; the rest are on the Areas page. */
  const areas = $derived(screen.spaceInterests.filter((i) => i.state === 'active'));
  /** The live areas each topic here is in, the main one first. */
  const areasOf = $derived(
    new Map(
      screen.projects.map((p) => [p.id, topicAreas(p, screen.session.replica).filter((a) => a.state !== 'archived')]),
    ),
  );
  const topicsIn = (area: Interest) => screen.projects.filter((p) => areasOf.get(p.id)!.some((a) => a.id === area.id));
  /** How many topics still need an area; a topic among them has no other row here. */
  const left = $derived(screen.unsortedTopics.length);
  /** The topic showing, highlighted under each of its areas. */
  const current = $derived(ui.page === 'tasks' ? ui.project : null);
  // Its main area opens so its row is in sight: only when the topic changes,
  // so he can still fold it away afterwards.
  $effect(() => {
    const id = current;
    untrack(() => {
      const [main, ...rest] = id ? (areasOf.get(id) ?? []) : [];
      if (main && ![main, ...rest].some((a) => ui.unfolded.includes(a.id))) ui.unfold(main.id, true);
    });
  });
  /** Its area's page isn't in this list, so the heading, which opens all of them, stands in. */
  const elsewhere = $derived(ui.page === 'interest' && !areas.some((a) => a.id === ui.interest));

  const add: MenuItem[] = [
    { label: 'New topic', onselect: () => ui.create('project') },
    { label: 'New area', onselect: () => ui.create('interest') },
  ];

  const alsoIn = (p: Project, area: Interest) =>
    `Also in ${areasOf
      .get(p.id)!
      .filter((a) => a.id !== area.id)
      .map((a) => a.name)
      .join(' and ')}`;
</script>

{#snippet topicItem(topic: Project, area: Interest)}
  {#snippet also()}
    {@const text = alsoIn(topic, area)}
    <span class="also" title={text}><Icon name="link" size="lg" label={text} /></span>
  {/snippet}
  <NavItem
    label={topic.name}
    active={current === topic.id}
    onclick={() => ui.showProject(topic.id)}
    dragId={topicDragId(area.id, topic.id)}
    end={areasOf.get(topic.id)!.length > 1 ? also : undefined}
  >
    {#snippet icon(active)}
      <Icon name="projects" size="xl" filled={active} color={projectHue(screen.session.replica, topic)} />
    {/snippet}
    {#snippet handle()}<DragHandle reveal label="Move {topic.name} to another area" />{/snippet}
  </NavItem>
{/snippet}

{#snippet newButton()}
  <Menu label="New area or topic" items={add} align="end">
    {#snippet trigger(props)}
      <Button {...props as object} variant="ghost" size="sm" label="New area or topic">
        {#snippet icon()}<Icon name="plus" />{/snippet}
      </Button>
    {/snippet}
  </Menu>
{/snippet}

<ListDrag reorder={false} onmove={(move) => dropTopic(screen, move)}>
  <NavSection
    title="Areas"
    active={ui.page === 'interests' || elsewhere}
    onclick={() => ui.showInterests()}
    action={newButton}
  >
    {#if left}
      <NavItem
        label="{left} {left === 1 ? 'topic' : 'topics'} to sort"
        active={ui.page === 'sort'}
        onclick={() => ui.showSort()}
      >
        {#snippet icon(active)}<Icon name="projects" size="xl" filled={active} />{/snippet}
      </NavItem>
    {/if}
    {#each areas as area (area.id)}
      {@const topics = topicsIn(area)}
      {@const row = { key: area.id, active: ui.page === 'interest' && ui.interest === area.id, onclick: () => ui.showInterest(area.id) }}
      {#if topics.length}
        <NavItem
          label={area.name}
          {...row}
          open={ui.unfolded.includes(area.id)}
          ontoggle={(shown) => ui.unfold(area.id, shown)}
          toggleLabel="Topics in {area.name}"
        >
          {#snippet icon(active)}<AreaIcon {area} size="xl" filled={active} />{/snippet}
          {#each topics as topic (topic.id)}{@render topicItem(topic, area)}{/each}
        </NavItem>
      {:else}
        <NavItem label={area.name} {...row}>
          {#snippet icon(active)}<AreaIcon {area} size="xl" filled={active} />{/snippet}
        </NavItem>
      {/if}
    {/each}
  </NavSection>
</ListDrag>

<style>
  .also {
    display: inline-flex;
  }
</style>
