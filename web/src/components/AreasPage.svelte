<script lang="ts">
  // Every area with its topics under it: the active ones, then Someday, then
  // closed topics and the archive, folded. An area shows its week; a topic in
  // several areas is under each and names the others. Dragging a topic moves
  // it from the area it was dragged from. Topics with no area are counted on
  // top, with a way to the page that sorts them.
  import { Button, Card, EmptyState, Icon, ListDrag, ListGroup, ListRow, Menu, PageHeader, type ListMove } from 'mica';
  import { keyHint } from '../lib/keyboard.svelte';
  import { topicAreas } from '../lib/areas';
  import { closedStatus } from '../lib/archive';
  import { budgetIn, interestHue } from '../lib/interests';
  import { CREATE_KEYS } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import { areaMenu } from '../lib/topic-menus';
  import { moveTopic } from '../lib/topics';
  import type { Interest, Project } from '../lib/types';
  import ArchivedList from './ArchivedList.svelte';
  import AreaIcon from './AreaIcon.svelte';
  import InterestWeek from './InterestWeek.svelte';
  import TopicRow from './TopicRow.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  const inState = (state: Interest['state']) => screen.spaceInterests.filter((i) => i.state === state);
  const active = $derived(inState('active'));
  const someday = $derived(inState('someday'));
  const archived = $derived(inState('archived'));
  let hideClosed = $state(true);
  let hideArchive = $state(true);

  const areasOf = $derived(new Map(screen.projects.map((p) => [p.id, topicAreas(p, replica).map((a) => a.id)])));
  const open = $derived(screen.projects.filter((p) => !closedStatus(p.status)));
  const closed = $derived(screen.projects.filter((p) => closedStatus(p.status)));
  const topicsIn = (area: Interest) => open.filter((p) => areasOf.get(p.id)!.includes(area.id));
  const unsorted = $derived(screen.unsortedTopics.length);

  /** A row's id in the drag: the same topic can show under several areas. */
  const dragId = (area: string, topic: string) => `${area}|${topic}`;

  /** A topic dropped on another area moves there from the one it was dragged from; in its own, it takes that place. */
  function moved({ id, from = '', to = '', index }: ListMove) {
    const topic = replica.projects.get(id.slice(id.indexOf('|') + 1));
    const area = replica.interests.get(to);
    if (!topic || !area) return;
    const undo = moveTopic(replica, topic.id, from, to, topicsIn(area), index);
    if (from !== to) ui.say(`Moved ${topic.name} to ${area.name}`, undo);
  }

  const taskWords = (n: number) => `${n} ${n === 1 ? 'task' : 'tasks'}`;
</script>

{#snippet topics(area: Interest, list: Project[])}
  {#if list.length}
    <ListGroup key={area.id} collapsible={false} aria-label="Topics in {area.name}">
      {#each list as topic (topic.id)}
        <TopicRow {screen} {topic} {area} dragId={dragId(area.id, topic.id)} />
      {/each}
    </ListGroup>
  {/if}
{/snippet}

{#snippet block(area: Interest)}
  {@const f = screen.interestFacts.get(area.id)}
  {@const list = topicsIn(area)}
  {@const loose = f?.loose.length ?? 0}
  {@const budget = budgetIn(area, screen.space ?? 'all')}
  <Card element="article" size="sm" class="area" data-area={area.id}>
    <ul>
      <ListRow onclick={() => ui.showInterest(area.id)}>
        {#snippet leading()}<AreaIcon {area} size="xl" tile />{/snippet}
        <span class="area-name">{area.name}</span>
        {#snippet description()}
          {area.why}{#if f?.quietDays}{area.why ? ' · ' : ''}<span class="quiet">Nothing in {f.quietDays} days</span>{/if}
        {/snippet}
        {#snippet end()}
          <Menu label="Actions for {area.name}" items={areaMenu(screen, area)} align="end">
            {#snippet trigger(props)}
              <Button {...props as object} variant="ghost" size="sm" label="More for {area.name}">
                {#snippet icon()}<Icon name="more" />{/snippet}
              </Button>
            {/snippet}
          </Menu>
        {/snippet}
      </ListRow>
    </ul>
    {#if f?.weekMs || budget}
      <div class="week"><InterestWeek size="sm" value={f?.weekMs ?? 0} limit={budget} color={interestHue(area)} /></div>
    {/if}
    {@render topics(area, list)}
    {#if loose}
      <ul>
        <ListRow size="sm" onclick={() => ui.showInterest(area.id)}>{taskWords(loose)} right in {area.name}</ListRow>
      </ul>
    {:else if !list.length}
      <p class="none">Nothing here yet</p>
    {/if}
  </Card>
{/snippet}

<main class="areas">
  <PageHeader title="Areas" breadcrumb={[{ label: screen.spaceName }]}>
    {#snippet actions()}
      <!-- The phone's New button, by the tab bar, already adds both. -->
      {#if !phone && screen.spaces.length}
        <Button shortcut={keyHint(CREATE_KEYS.project.join(' '))} onclick={() => ui.create('project')}>New topic</Button>
        <Button shortcut={keyHint(CREATE_KEYS.interest.join(' '))} onclick={() => ui.create('interest')}>New area</Button>
      {/if}
    {/snippet}
  </PageHeader>

  <div class="body">
    <ListDrag onmove={moved}>
      {#if unsorted}
        <section class="unsorted">
          <p>{unsorted === 1 ? '1 topic still needs' : `${unsorted} topics still need`} an area.</p>
          <Button onclick={() => ui.showSort()}>Sort them</Button>
        </section>
      {/if}
      {#if active.length}
        {#each active as area (area.id)}{@render block(area)}{/each}
      {:else if !someday.length}
        <EmptyState
          title="No areas yet"
          description="An area is a part of your life you keep coming back to, like a home, a hobby or paperwork. Topics, tasks and habits sit inside it."
        >
          {#snippet action()}<Button variant="primary" onclick={() => ui.create('interest')}>New area</Button>{/snippet}
        </EmptyState>
      {/if}
      {#if someday.length}
        <h2>Someday</h2>
        {#each someday as area (area.id)}{@render block(area)}{/each}
      {/if}
    </ListDrag>

    <div class="folded">
      {#if closed.length}
        <ListGroup title="Closed topics" count={closed.length} bind:collapsed={hideClosed}>
          {#each closed as topic (topic.id)}<TopicRow {screen} {topic} />{/each}
        </ListGroup>
      {/if}
      {#if archived.length}
        <ListGroup title="Archived areas" count={archived.length} bind:collapsed={hideArchive}>
          {#each archived as area (area.id)}
            <ListRow muted onclick={() => ui.showInterest(area.id)}>
              {#snippet leading()}<AreaIcon {area} />{/snippet}
              {area.name}
              {#snippet end()}
                <Menu label="Actions for {area.name}" items={areaMenu(screen, area)} align="end">
                  {#snippet trigger(props)}
                    <Button {...props as object} variant="ghost" size="sm" label="More for {area.name}">
                      {#snippet icon()}<Icon name="more" />{/snippet}
                    </Button>
                  {/snippet}
                </Menu>
              {/snippet}
            </ListRow>
          {/each}
        </ListGroup>
      {/if}
      <ArchivedList {screen} projects={screen.archivedProjects} />
    </div>
  </div>
</main>

<style>
  .areas {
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

  .body :global(.area + .area),
  .body :global(.area + h2),
  .body :global(h2 + .area),
  .unsorted + :global(.area) {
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

  .area-name {
    font: var(--mica-type-title-medium);
    letter-spacing: var(--mica-tracking-title-medium);
  }

  .week {
    max-width: 420px;
    padding: 0 var(--mica-space-4) var(--mica-space-2);
  }

  .unsorted {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-3);
  }

  .unsorted p,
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
