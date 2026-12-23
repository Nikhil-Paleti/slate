<script lang="ts">
  // Topics made before every topic had a space, to put into one: tick some
  // and choose a space, or drag one onto it. He can stop and come back.
  import { Button, Checkbox, EmptyState, Icon, ListDrag, ListGroup, ListRow, PageHeader, TextField, type ListMove } from 'mica';
  import { topicSpaces } from '../lib/space-items';
  import { createSpace } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import { putInSpace } from '../lib/topics';
  import type { Space } from '../lib/types';
  import SpaceIcon from './SpaceIcon.svelte';
  import TopicRow from './TopicRow.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const left = $derived(screen.unsortedTopics);
  /** Every space, even one with nothing in it yet. */
  const spaces = $derived(screen.spaces.filter((a) => a.state !== 'archived'));
  const inSpace = $derived(
    new Map(spaces.map((a) => [a.id, screen.topics.filter((p) => topicSpaces(p, replica).some((x) => x.id === a.id))])),
  );

  let ticked = $state<string[]>([]);
  /** What's ticked and still here. */
  const picked = $derived(left.filter((p) => ticked.includes(p.id)));
  let fresh = $state('');

  function toggle(id: string) {
    ticked = ticked.includes(id) ? ticked.filter((x) => x !== id) : [...ticked, id];
  }

  function put(ids: string[], space: { id: string; name: string }, undoAll?: () => void) {
    if (!ids.length) return;
    const one = replica.topics.get(ids[0]!)?.name ?? 'It';
    const undo = putInSpace(replica, ids, space.id);
    ticked = ticked.filter((x) => !ids.includes(x));
    ui.say(`${ids.length === 1 ? one : `${ids.length} topics`} put in ${space.name}`, undoAll ?? undo);
  }

  /** A topic dragged onto a space goes there. */
  function dropped({ id, to }: ListMove) {
    const space = to ? replica.spaces.get(to) : undefined;
    // Dragging one of the ticked ones takes them all along.
    if (space) put(picked.some((p) => p.id === id) ? picked.map((p) => p.id) : [id], space);
  }

  /** A new space, holding what's ticked. */
  function addSpace() {
    const name = fresh.trim();
    if (!name) return;
    const same = spaces.find((a) => a.name.toLowerCase() === name.toLowerCase());
    const id = same?.id ?? createSpace(replica, replica.spaces.values(), name, '', true)?.id;
    fresh = '';
    if (id) put(picked.map((p) => p.id), { id, name: same?.name ?? name });
  }

  const what = $derived(
    !picked.length
      ? phone
        ? 'Tick topics, then choose a space.'
        : 'Tick topics and choose a space, or drag a topic onto one.'
      : `Choose a space for ${picked.length === 1 ? picked[0]!.name : `these ${picked.length}`}.`,
  );
</script>

{#snippet target(space: Space)}
  <ListGroup title={space.name} key={space.id} count={inSpace.get(space.id)!.length} collapsible={false} data-space={space.id}>
    {#snippet icon()}<SpaceIcon {space} />{/snippet}
    {#snippet actions()}
      <Button size="sm" disabled={!picked.length} label="Put in {space.name}" onclick={() => put(picked.map((p) => p.id), space)}>
        Put here
      </Button>
    {/snippet}
    {#each inSpace.get(space.id)! as topic (topic.id)}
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
    description="Every topic needs at least one space. You can stop and come back."
    breadcrumb={[{ label: 'Spaces', onclick: () => ui.showSpaces() }]}
  >
    {#snippet actions()}
      {#if left.length}<Button onclick={() => ui.showSpaces()}>Finish later</Button>{/if}
    {/snippet}
  </PageHeader>

  {#if !left.length}
    <EmptyState title="Every topic has a space" description="You can put a topic in more spaces from its menu.">
      {#snippet action()}<Button variant="primary" onclick={() => ui.showSpaces()}>Open Spaces</Button>{/snippet}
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
        <section class="spaces" aria-label="Spaces">
          <p aria-live="polite">{what}</p>
          {#each spaces as space (space.id)}{@render target(space)}{/each}
          <form
            onsubmit={(e) => {
              e.preventDefault();
              addSpace();
            }}
          >
            <TextField label={spaces.length ? 'Or name a new space' : 'Name a space'} bind:value={fresh} />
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

  /* The spaces stay in reach while a long list of topics scrolls. */
  .split:not(.phone) .spaces {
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
    align-items: center;
    gap: var(--mica-space-2);
    padding: var(--mica-space-3) var(--mica-space-4);
  }

  form > :global(:first-child) {
    flex: 1;
  }
</style>
