<script lang="ts">
  // Every space with its topics under it: the active ones, then Someday, then
  // the closed spaces and topics, folded. A space shows its week; a topic in
  // several spaces is under each and names the others. Dragging a topic moves
  // it from the space it was dragged from. Topics with no space are counted on
  // top, with a way to the page that sorts them.
  import { Button, Card, EmptyState, Icon, ListDrag, ListGroup, ListRow, Menu, PageHeader } from 'mica';
  import { keyHint } from '../lib/keyboard.svelte';
  import { topicSpaces } from '../lib/space-items';
  import { closedStatus } from '../lib/archive';
  import { hoursText } from '../lib/spaces';
  import { CREATE_KEYS } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import { spaceMenu, dropTopic, topicDragId } from '../lib/topic-menus';
  import type { Space, Topic } from '../lib/types';
  import SpaceIcon from './SpaceIcon.svelte';
  import ClosedList from './ClosedList.svelte';
  import TopicRow from './TopicRow.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  const inState = (state: Space['state']) => screen.spaces.filter((i) => i.state === state);
  const active = $derived(inState('active'));
  const someday = $derived(inState('someday'));
  const closed = $derived(inState('archived'));

  const spacesOf = $derived(new Map(screen.topics.map((p) => [p.id, topicSpaces(p, replica).map((a) => a.id)])));
  const open = $derived(screen.topics.filter((p) => !closedStatus(p.status)));
  const topicsIn = (space: Space) => open.filter((p) => spacesOf.get(p.id)!.includes(space.id));
  const unsorted = $derived(screen.unsortedTopics.length);

  /** The topics a space shows, for the place one dropped there takes. */
  const shownIn = (id = '') => {
    const space = replica.spaces.get(id);
    return space ? topicsIn(space) : [];
  };

  const taskWords = (n: number) => `${n} ${n === 1 ? 'task' : 'tasks'}`;
</script>

{#snippet topics(space: Space, list: Topic[])}
  {#if list.length}
    <ListGroup key={space.id} collapsible={false} aria-label="Topics in {space.name}">
      {#each list as topic (topic.id)}
        <TopicRow {screen} {topic} {space} dragId={topicDragId(space.id, topic.id)} />
      {/each}
    </ListGroup>
  {/if}
{/snippet}

{#snippet block(space: Space)}
  {@const f = screen.spaceFacts.get(space.id)}
  {@const list = topicsIn(space)}
  {@const loose = f?.loose.length ?? 0}
  <Card element="article" size="sm" class="space" data-space={space.id}>
    <ul>
      <ListRow onclick={() => ui.showSpace(space.id)}>
        {#snippet leading()}<SpaceIcon {space} size="xl" tile />{/snippet}
        <span class="space-name">{space.name}</span>
        {#snippet description()}
          {space.why}{#if f?.quietDays}{space.why ? ' · ' : ''}<span class="quiet">Nothing in {f.quietDays} days</span>{/if}
        {/snippet}
        {#snippet end()}
          <Menu label="Actions for {space.name}" items={spaceMenu(screen, space)} align="end">
            {#snippet trigger(props)}
              <Button {...props as object} variant="ghost" size="sm" label="More for {space.name}">
                {#snippet icon()}<Icon name="more" />{/snippet}
              </Button>
            {/snippet}
          </Menu>
        {/snippet}
      </ListRow>
    </ul>
    {#if f?.weekMs}<p class="week">{hoursText(f.weekMs)} logged this week</p>{/if}
    {@render topics(space, list)}
    {#if loose}
      <ul>
        <ListRow size="sm" onclick={() => ui.showSpace(space.id)}>{taskWords(loose)} directly in {space.name}</ListRow>
      </ul>
    {:else if !list.length}
      <p class="none">Nothing here yet</p>
    {/if}
  </Card>
{/snippet}

<main class="spaces">
  <PageHeader title="Spaces">
    {#snippet actions()}
      <!-- The phone's New button, by the tab bar, already adds both. -->
      {#if !phone}
        <Button shortcut={keyHint(CREATE_KEYS.topic.join(' '))} onclick={() => ui.create('topic')}>New topic</Button>
        <Button shortcut={keyHint(CREATE_KEYS.space.join(' '))} onclick={() => ui.create('space')}>New space</Button>
      {/if}
    {/snippet}
  </PageHeader>

  <div class="body">
    <ListDrag onmove={(move) => dropTopic(screen, move, shownIn(move.to))}>
      {#if unsorted}
        <section class="unsorted">
          <p>{unsorted === 1 ? '1 topic still needs' : `${unsorted} topics still need`} a space.</p>
          <Button onclick={() => ui.showSort()}>Sort them</Button>
        </section>
      {/if}
      {#if active.length}
        {#each active as space (space.id)}{@render block(space)}{/each}
      {:else if !someday.length}
        <EmptyState
          title="No spaces yet"
          description="A space is a part of your life you keep coming back to, like a home, a hobby or paperwork. Topics, tasks and habits sit inside it."
        >
          {#snippet action()}<Button variant="primary" onclick={() => ui.create('space')}>New space</Button>{/snippet}
        </EmptyState>
      {/if}
      {#if someday.length}
        <h2>Someday</h2>
        {#each someday as space (space.id)}{@render block(space)}{/each}
      {/if}
    </ListDrag>

    <ClosedList {screen} spaces={closed} topics={screen.closedTopics} />
  </div>
</main>

<style>
  .spaces {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
    overflow-y: auto;
    padding-bottom: var(--page-end, 0);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding: var(--mica-space-3) var(--mica-space-4) var(--mica-space-6);
  }

  /* A card has an edge of its own, so its rows go without a fill. */
  .body :global(.space) {
    --mica-list-item-container: transparent;
  }

  .body :global(.space + .space),
  .body :global(.space + h2),
  .body :global(h2 + .space),
  .unsorted + :global(.space) {
    margin-top: var(--mica-space-4);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  h2 {
    margin: 0;
    font: var(--mica-type-title-medium);
    letter-spacing: var(--mica-tracking-title-medium);
  }

  .space-name {
    font: var(--mica-type-title-medium);
    letter-spacing: var(--mica-tracking-title-medium);
  }

  .week {
    padding: 0 var(--mica-space-4) var(--mica-space-2);
  }

  .unsorted {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-3);
  }

  .unsorted p,
  .week,
  .none {
    margin: 0;
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }

  .none {
    padding: var(--mica-space-2) var(--mica-space-4);
  }

  .quiet {
    color: var(--mica-warn-text);
  }
</style>
