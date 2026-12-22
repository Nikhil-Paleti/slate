<script lang="ts">
  // Topics made before every topic had an area, to put into one: tick some
  // and choose an area, or drag one onto it. He can stop and come back.
  import { Button, Checkbox, EmptyState, Icon, ListDrag, ListGroup, ListRow, PageHeader, TextField, type ListMove } from 'mica';
  import { topicAreas } from '../lib/areas';
  import { createInterest } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { putInArea } from '../lib/topics';
  import type { Interest } from '../lib/types';
  import AreaIcon from './AreaIcon.svelte';
  import TopicRow from './TopicRow.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const left = $derived(screen.unsortedTopics);
  /** Every area, even one with nothing in this space yet. */
  const areas = $derived(screen.interests.filter((a) => a.state !== 'archived'));
  const inArea = $derived(
    new Map(areas.map((a) => [a.id, screen.projects.filter((p) => topicAreas(p, replica).some((x) => x.id === a.id))])),
  );

  let ticked = $state<string[]>([]);
  /** What's ticked and still here. */
  const picked = $derived(left.filter((p) => ticked.includes(p.id)));
  let fresh = $state('');

  function toggle(id: string) {
    ticked = ticked.includes(id) ? ticked.filter((x) => x !== id) : [...ticked, id];
  }

  function put(ids: string[], area: { id: string; name: string }, undoAll?: () => void) {
    if (!ids.length) return;
    const one = replica.projects.get(ids[0]!)?.name ?? 'It';
    const undo = putInArea(replica, ids, area.id);
    ticked = ticked.filter((x) => !ids.includes(x));
    ui.say(`${ids.length === 1 ? one : `${ids.length} topics`} put in ${area.name}`, undoAll ?? undo);
  }

  /** A topic dragged onto an area goes there. */
  function dropped({ id, to }: ListMove) {
    const area = to ? replica.interests.get(to) : undefined;
    // Dragging one of the ticked ones takes them all along.
    if (area) put(picked.some((p) => p.id === id) ? picked.map((p) => p.id) : [id], area);
  }

  /** A new area, holding what's ticked. */
  function addArea() {
    const name = fresh.trim();
    if (!name) return;
    const same = areas.find((a) => a.name.toLowerCase() === name.toLowerCase());
    const id = same?.id ?? createInterest(replica, replica.interests.values(), name, '', true)?.id;
    fresh = '';
    if (id) put(picked.map((p) => p.id), { id, name: same?.name ?? name });
  }

  const what = $derived(
    !picked.length
      ? phone
        ? 'Tick topics, then choose an area.'
        : 'Tick topics and choose an area, or drag a topic onto one.'
      : `Choose an area for ${picked.length === 1 ? picked[0]!.name : `these ${picked.length}`}.`,
  );
</script>

{#snippet target(area: Interest)}
  <ListGroup title={area.name} key={area.id} count={inArea.get(area.id)!.length} collapsible={false} data-area={area.id}>
    {#snippet icon()}<AreaIcon {area} />{/snippet}
    {#snippet actions()}
      <Button size="sm" disabled={!picked.length} label="Put in {area.name}" onclick={() => put(picked.map((p) => p.id), area)}>
        Put here
      </Button>
    {/snippet}
    {#each inArea.get(area.id)! as topic (topic.id)}
      <ListRow size="sm" muted>
        {#snippet leading()}<Icon name="projects" />{/snippet}
        {topic.name}
      </ListRow>
    {/each}
  </ListGroup>
{/snippet}

<main class="sort">
  <PageHeader
    title="Sort your topics"
    description="Every topic needs at least one area. You can stop and come back."
    breadcrumb={[{ label: 'Areas', onclick: () => ui.showInterests() }]}
  >
    {#snippet actions()}
      {#if left.length}<Button onclick={() => ui.showInterests()}>Finish later</Button>{/if}
    {/snippet}
  </PageHeader>

  {#if !left.length}
    <EmptyState title="Every topic has an area" description="You can put a topic in more areas from its menu.">
      {#snippet action()}<Button variant="primary" onclick={() => ui.showInterests()}>Open Areas</Button>{/snippet}
    </EmptyState>
  {:else}
    <ListDrag onmove={dropped}>
      <div class="split" class:phone>
        <section aria-label="Topics to sort">
          <ListGroup title={picked.length ? `${picked.length} of ${left.length} ticked` : 'To sort'} key="" count={picked.length ? undefined : left.length} collapsible={false} sticky>
            {#snippet actions()}
              {#if picked.length}
                <Button variant="ghost" size="sm" onclick={() => (ticked = [])}>Clear</Button>
              {:else if left.length > 1}
                <Button variant="ghost" size="sm" onclick={() => (ticked = left.map((p) => p.id))}>Tick all</Button>
              {/if}
            {/snippet}
            {#each left as topic (topic.id)}
              {@const on = ticked.includes(topic.id)}
              <TopicRow {screen} {topic} dragId={topic.id} selected={on} onclick={() => toggle(topic.id)}>
                {#snippet leading()}<Checkbox checked={on} aria-label={topic.name} onchange={() => toggle(topic.id)} />{/snippet}
              </TopicRow>
            {/each}
          </ListGroup>
        </section>
        <section class="areas" aria-label="Areas">
          <p aria-live="polite">{what}</p>
          {#each areas as area (area.id)}{@render target(area)}{/each}
          <form
            onsubmit={(e) => {
              e.preventDefault();
              addArea();
            }}
          >
            <TextField label={areas.length ? 'Or name a new area' : 'Name an area'} bind:value={fresh} />
            <Button type="submit" disabled={!fresh.trim()}>{picked.length ? 'Put there' : 'Add'}</Button>
          </form>
        </section>
      </div>
    </ListDrag>
  {/if}
</main>

<style>
  .sort {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
    overflow-y: auto;
    padding-bottom: var(--page-end, 0);
  }

  .split {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(260px, 2fr);
    gap: var(--mica-space-6);
    padding: var(--mica-space-3) var(--mica-space-4) var(--mica-space-6);
  }

  .split.phone {
    grid-template-columns: minmax(0, 1fr);
  }

  /* The areas stay in reach while a long list of topics scrolls. */
  .split:not(.phone) .areas {
    position: sticky;
    top: var(--mica-space-3);
    align-self: start;
  }

  p {
    margin: 0;
    padding: 0 var(--mica-space-4) var(--mica-space-2);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }

  form {
    display: flex;
    align-items: flex-end;
    gap: var(--mica-space-2);
    padding: var(--mica-space-3) var(--mica-space-4);
  }

  form > :global(:first-child) {
    flex: 1;
  }
</style>
