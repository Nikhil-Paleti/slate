<script lang="ts">
  // A task or note itself: its title and description, its properties, and
  // what hangs off it (checklist, relations, time, history). In the
  // side bar it is one column. As a page the text has a column of its own
  // and the rest sits in a pane beside it, or under it where there's no
  // room. The title and description come first either way.
  import { Button, Card, Icon, ListGroup, ListRow, RelativeTime, Sheet, TextField } from 'mica';
  import { tick, untrack } from 'svelte';
  import * as act from '../lib/actions';
  import { agentHistory } from '../lib/agent-history';
  import type { AgentChanges } from '../lib/api';
  import type { Screen } from '../lib/screen.svelte';
  import { titleOf } from '../lib/names';
  import { planning } from '../lib/planning.svelte';
  import { isNote, type Task } from '../lib/types';
  import { agentEditText, oneLine } from '../lib/view';
  import BlockedLine from './BlockedLine.svelte';
  import Checklist from './Checklist.svelte';
  import Details from './Details.svelte';
  import PageText from './PageText.svelte';
  import PlanBox from './PlanBox.svelte';
  import PriorityPick from './PriorityPick.svelte';
  import Relations from './Relations.svelte';
  import StatusPick from './StatusPick.svelte';
  import TimeTracker from './TimeTracker.svelte';

  let {
    screen,
    task,
    page = false,
    phone = false,
    ref = $bindable(),
  }: {
    screen: Screen;
    task: Task;
    /** Laid out as a page: the text, with the details in a pane beside it. */
    page?: boolean;
    /** A page on a phone: the details wait in a sheet at the bottom. */
    phone?: boolean;
    /** The element all of it sits in. */
    ref?: HTMLElement;
  } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  /** The new card, while this is its page: its title fills in its fields, and a note shows what makes it a task. */
  const fresh = $derived(screen.newCard?.id === task.id ? screen.newCard : null);
  /** What's in its way, named under its title. */
  const blockers = $derived(screen.blockersOf(task));
  /** The server's list of what agents changed here, once it has come. */
  let agentList = $state.raw<{ task: string; list: AgentChanges } | null>(null);
  const offline = $derived(screen.session.sync.connection === 'offline');
  $effect(() => {
    // Asked for as the task opens, and again shortly after it changes or the server is back.
    const id = task.id;
    // Agents change nothing on a card that isn't made yet.
    if (!task.created) return;
    void task.updated;
    void offline;
    let over = false;
    const again = untrack(() => agentList?.task === id);
    const wait = setTimeout(
      async () => {
        const list = await screen.session.agentChanges(id);
        if (list && !over) agentList = { task: id, list };
      },
      again ? 500 : 0,
    );
    return () => {
      over = true;
      clearTimeout(wait);
    };
  });
  const marks = $derived(
    agentHistory(task, agentList?.task === task.id ? agentList.list : null, screen.marks.get(task.id) ?? [], replica),
  );

  const note = $derived(isNote(task));

  // The box that asks for a plan gives focus back to the status it was picked on.
  $effect(() => {
    if (planning.asked?.id !== task.id) return;
    return () =>
      void tick().then(() => {
        if (document.activeElement === document.body) ref?.querySelector<HTMLElement>('#p-status')?.focus();
      });
  });

  let detailsOpen = $state(false);

  /** `id` because the last of it can be saved as another task takes its place. */
  function saveDescription(text: string, id: string) {
    const it = task.id === id ? task : replica.tasks.get(id);
    if (it) act.describe(replica, it, text);
  }

  // Escape in a field leaves the field; anywhere else is for what shows the task.
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      const t = e.target as HTMLElement;
      if (!t.matches('input, textarea')) return;
      t.blur();
      e.stopPropagation();
      e.preventDefault();
    }
  }
</script>

<!-- What it is: its title and description. -->
{#snippet words()}
  <!-- Text until he's on it. It grows with a long title; Enter finishes it, and a pasted line break becomes a space. -->
  <div class="title">
    {#if fresh}
      <!-- svelte-ignore a11y_autofocus -->
      <TextField
        quiet
        multiline
        grow
        autofocus
        label="Title"
        hideLabel
        placeholder="What is it?"
        autocomplete="off"
        spellcheck="false"
        bind:value={() => fresh.title, (text) => fresh.type(text)}
        highlight={fresh.marks}
        onblur={() => fresh.settle()}
        onkeydown={(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) => {
          // Enter is done with the title, and a habit is all in its title. Escape in an empty one leaves.
          const done = e.key === 'Enter' && !e.isComposing;
          if (!done && !(e.key === 'Escape' && !fresh.title)) return;
          e.preventDefault();
          e.stopPropagation();
          if (done && fresh.kind !== 'habit') e.currentTarget.blur();
          else ui.back();
        }}
      />
    {:else}
      <TextField
        quiet
        multiline
        grow
        label="Title"
        hideLabel
        value={task.title}
        onchange={(e: Event & { currentTarget: HTMLTextAreaElement }) => act.rename(replica, task, oneLine(e.currentTarget.value))}
        onkeydown={(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            e.currentTarget.blur();
          }
        }}
      />
    {/if}
  </div>

  {#if blockers.length}
    <BlockedLine {blockers} maxWidth={480} onopen={(other) => (ui.open = other.id)} />
  {/if}

  {#if phone && fresh?.kind !== 'habit'}
    <div class="quick">
      <StatusPick {screen} {task} id="q-status" />
      {#if !note}<PriorityPick {screen} {task} id="q-priority" />{/if}
      <Button onclick={() => (detailsOpen = true)}>Details</Button>
    </div>
  {/if}

  <div class="description">
    {#key task.id}
      <PageText
        of={task.id}
        text={task.description}
        onsave={saveDescription}
        placeholder={note ? 'Write your note…' : 'Add a description…'}
        label={note ? 'Note' : 'Description'}
        large={page}
      />
    {/key}
  </div>
{/snippet}

<!-- The time on it. -->
{#snippet spent()}
  {#if !note}
    <TimeTracker {screen} {task} />
  {/if}
{/snippet}

{#snippet history()}
  <ListGroup title="History" collapsible={false}>
    {#each marks as m (m.key)}
      <ListRow size="sm">
        {#snippet leading()}<Icon name="bot" size="lg" />{/snippet}
        {agentEditText(m)}
        {#snippet description()}{m.agent} · <RelativeTime value={m.at} />{#if m.settled === 'undone'} · undone{/if}{/snippet}
        {#snippet end()}
          {#if !m.settled}
            <Button variant="ghost" size="sm" onclick={() => replica.undoAgentEdit(m)}>Undo</Button>
          {/if}
        {/snippet}
      </ListRow>
    {/each}
    {#if task.updated > task.created}
      <ListRow size="sm">Last changed <RelativeTime value={task.updated} /></ListRow>
    {/if}
    <ListRow size="sm">Created {new Date(task.created).toLocaleDateString()}</ListRow>
  </ListGroup>
{/snippet}

<!-- What sits beside a page's text, or in a phone's sheet. -->
{#snippet aside()}
  <div class="column">
    {#if fresh?.kind === 'habit'}
      <p class="about" role="status">{fresh.hint}</p>
    {:else}
      <Details {screen} {task} />
      {@render spent()}
      {#if !fresh}{@render history()}{/if}
    {/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="body" class:page bind:this={ref} {onkeydown}>
  {#if page}
    <!-- Focused as the page opens, unless its title is, so Space, Page Down and the arrows scroll it at once: autofocus is where mica's page motion puts focus. -->
    <div {@attach fresh ? undefined : (el) => el.setAttribute('autofocus', '')} class="text" role="group" aria-label={titleOf(task)} tabindex="-1">
      <div class="column">
        {@render words()}
        {#if fresh?.kind !== 'habit'}
          <Checklist {screen} {task} />
          <Relations {screen} {task} />
        {/if}
      </div>
    </div>
    {#if phone}
      <Sheet
        bottom
        bind:open={detailsOpen}
        title="Details"
        onkeydown={(e: KeyboardEvent) => {
          // Only the sheet closes, not the task under it.
          if (e.key !== 'Escape' || e.defaultPrevented) return;
          detailsOpen = false;
          e.preventDefault();
        }}
      >
        {@render aside()}
      </Sheet>
    {:else}
      <Card class="details" role="complementary" aria-label="Details">{@render aside()}</Card>
    {/if}
  {:else}
    {@render words()}
    <Details {screen} {task} />
    <Checklist {screen} {task} />
    <Relations {screen} {task} />
    {@render spent()}
    {@render history()}
  {/if}
</div>

{#if planning.asked?.id === task.id}
  <PlanBox {screen} asked={planning.asked} />
{/if}

<style>
  /* Holds the labels only screen readers get, so they scroll with the task instead of reaching past the window. */
  .body {
    position: relative;
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  /* The page: one column until there's room for the details beside the text
     (Material's expanded width, 840px), then a column each. The page scrolls
     as one, and the details stay in view beside it. TaskPage is the container. */
  .body.page {
    --reading: 680px;
    --side: max(var(--mica-space-4), (100% - var(--reading)) / 2);
    padding: 0;
    gap: 0;
  }

  .text {
    position: relative;
    outline: none;
    padding: var(--mica-space-2) var(--side) var(--mica-space-6);
  }

  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-2);
  }

  .column {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-5);
  }

  /* The box has an edge of its own, so its rows go without a fill. */
  .page > :global(.details) {
    --mica-list-item-container: transparent;
    position: relative;
    margin: 0 var(--side) var(--mica-space-6);
  }

  /* They reach the box's edges, so their words line up with the rest of it. */
  .page > :global(.details .mica-list-group),
  .page > :global(.details .entries) {
    margin-inline: calc(-1 * var(--mica-space-4));
  }

  .title {
    font: var(--mica-type-title-large);
    letter-spacing: var(--mica-tracking-title-large);
  }

  .page .title {
    font: var(--mica-type-headline-medium);
    letter-spacing: var(--mica-tracking-headline-medium);
  }

  @container task-page (max-width: 599px) {
    .page .title {
      font: var(--mica-type-headline-small);
      letter-spacing: var(--mica-tracking-headline-small);
    }
  }

  @container task-page (min-width: 840px) {
    .body.page {
      display: grid;
      /* Material keeps a supporting pane 360px wide. */
      grid-template-columns: minmax(0, 1fr) 360px;
      align-items: start;
    }

    .page > :global(.details) {
      position: sticky;
      top: calc(var(--mica-header-height) + var(--mica-space-2));
      box-sizing: border-box;
      max-height: calc(100cqh - var(--mica-header-height) - var(--mica-space-6));
      overflow-y: auto;
      margin: var(--mica-space-2) var(--mica-space-4) var(--mica-space-4) 0;
    }
  }

  .about {
    margin: 0;
    padding: var(--mica-space-3);
    border-radius: var(--mica-shape-medium);
    background: var(--mica-surface-container);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }
</style>
