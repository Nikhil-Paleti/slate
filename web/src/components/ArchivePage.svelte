<script lang="ts">
  // The archive: past work found by its words, on this device. It opens on
  // what's archived, newest first; typing searches titles, descriptions,
  // checklists and time notes, archived and live alike, with archived work
  // listed last. Filters narrow it by kind, project, interest and when the
  // work closed. A row opens it; Unarchive, or Reopen on a project, brings it back.
  import { Badge, Button, DateField, EmptyState, Highlight, Icon, ListRow, PageHeader, SegmentedControl, Select, TextField } from 'mica';
  import { unarchiveTask } from '../lib/actions';
  import { closedAt } from '../lib/archive';
  import { searchHistory, wordRanges, HISTORY_LIMIT, type Hit, type HitKind, type Showing } from '../lib/history';
  import { sortedInterests } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { bringTopicBack } from '../lib/topic-menus';
  import { dayLabel } from '../lib/view';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let text = $state('');
  let showing = $state<Showing>('archived');
  let kind = $state<HitKind | 'any'>('any');
  let project = $state<string>('any');
  let interest = $state<string>('any');
  let from = $state<string | undefined>();
  let to = $state<string | undefined>();

  // Words search everything; with none, the page lists the archive.
  let typed = $state(false);
  $effect(() => {
    const has = text.trim() !== '';
    if (has !== typed) {
      typed = has;
      showing = has ? 'all' : 'archived';
    }
  });

  const SHOWING = [
    { value: 'archived' as Showing, label: 'Archived' },
    { value: 'all' as Showing, label: 'Everything' },
    { value: 'live' as Showing, label: 'Not archived' },
  ];
  const KINDS = [
    { value: 'any' as const, label: 'Any kind' },
    { value: 'task' as const, label: 'Tasks' },
    { value: 'note' as const, label: 'Notes' },
    { value: 'project' as const, label: 'Topics' },
  ];
  const space = $derived(screen.space ?? 'all');
  const projectOptions = $derived([
    { value: 'any', label: 'Any topic' },
    ...[...replica.projects.values()]
      .filter((p) => !p.deleted && (space === 'all' || p.space_id === space))
      .sort((a, b) => a.name.localeCompare(b.name))
      .map((p) => ({ value: p.id, label: p.name })),
  ]);
  const interestChoices = $derived([
    { value: 'any', label: 'Any area' },
    ...sortedInterests(replica.interests.values()).map((i) => ({ value: i.id, label: i.name })),
  ]);

  const hits = $derived(
    searchHistory(replica, {
      text,
      space,
      kind: kind === 'any' ? null : kind,
      project: project === 'any' ? null : project,
      interest: interest === 'any' ? null : interest,
      showing,
      from: from ?? null,
      to: to ?? null,
    }),
  );
  const filtered = $derived(kind !== 'any' || project !== 'any' || interest !== 'any' || !!from || !!to);

  function clear() {
    kind = 'any';
    project = 'any';
    interest = 'any';
    from = undefined;
    to = undefined;
  }

  function open(h: Hit) {
    if (h.project) ui.showProject(h.project.id);
    else if (h.task) {
      ui.selected = h.task.id;
      ui.open = h.task.id;
    }
  }

  function unarchive(e: MouseEvent, h: Hit) {
    e.stopPropagation();
    if (h.project) bringTopicBack(screen, h.project);
    else if (h.task) unarchiveTask(replica, h.task);
  }

  const ICONS = { task: 'checklist', note: 'note', project: 'projects' } as const;
  const when = (h: Hit) => {
    const closed = closedAt((h.task ?? h.project)!);
    return closed != null ? `Closed ${dayLabel(closed, screen.now)}` : `Made ${dayLabel(h.at, screen.now)}`;
  };
</script>

<main class="archive">
  <PageHeader title="Archive">
    {#snippet below()}
      <div class="filters" class:phone>
        <TextField label="Search past work" hideLabel placeholder="Search tasks, notes and topics" bind:value={text} size="sm" class="words">
          {#snippet icon()}<Icon name="search" />{/snippet}
        </TextField>
        <SegmentedControl label="Show" options={SHOWING} bind:value={showing} />
        <Select label="Kind" options={KINDS} bind:value={kind} size="sm" />
        <Select label="Topic" options={projectOptions} bind:value={project} size="sm" searchable />
        <Select label="Area" options={interestChoices} bind:value={interest} size="sm" searchable />
        <DateField label="Closed from" placeholder="From" bind:value={from} size="sm" max={to} />
        <DateField label="Closed until" placeholder="Until" bind:value={to} size="sm" min={from} />
        {#if filtered}
          <Button variant="ghost" onclick={clear}>Clear filters</Button>
        {/if}
      </div>
    {/snippet}
  </PageHeader>

  {#if !hits.length}
    <EmptyState
      title={text.trim() ? 'Nothing matches' : showing === 'archived' ? 'Nothing archived yet' : 'Nothing here'}
      description={text.trim() || filtered ? 'Try other words, or clear the filters.' : 'Archive a task or note from its row, or with E, close a topic from its menu, or set a delay in Settings to archive closed work for you.'}
    >
      {#snippet icon()}<Icon name="archive" size="xl" />{/snippet}
    </EmptyState>
  {:else}
    <ul class="hits">
      {#each hits as h (h.kind + (h.task?.id ?? h.project?.id))}
        <ListRow muted={h.archived} onclick={() => open(h)}>
          {#snippet leading()}<Icon name={ICONS[h.kind]} size="lg" />{/snippet}
          <span class="title">
            {#if h.kind === 'task' && h.task}<span class="key mono">{screen.key(h.task)}</span>{' '}{/if}<Highlight text={h.title} ranges={wordRanges(h.title, text)} />
          </span>
          {#snippet description()}
            {#if h.snippet}<Highlight text={h.snippet} ranges={wordRanges(h.snippet, text)} />{:else}{when(h)}{/if}
          {/snippet}
          {#snippet end()}
            {#if h.archived}
              <Badge color="gray" variant="soft">{h.project ? 'Closed' : 'Archived'}</Badge>
              {#if h.project || h.task?.archived_at != null}
                <Button variant="ghost" size="sm" onclick={(e: MouseEvent) => unarchive(e, h)}>{h.project ? 'Reopen' : 'Unarchive'}</Button>
              {/if}
            {/if}
          {/snippet}
        </ListRow>
      {/each}
    </ul>
    {#if hits.length >= HISTORY_LIMIT}
      <p class="more">Showing the first {HISTORY_LIMIT}. Add words or filters to narrow it.</p>
    {/if}
  {/if}
</main>

<style>
  .archive {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    position: relative;
    overflow: auto;
    padding-bottom: var(--page-end, 0);
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
    padding-bottom: var(--mica-space-1);
  }

  .filters :global(.words) {
    flex: 1 1 16rem;
    min-width: 12rem;
  }

  .filters.phone :global(.words) {
    flex-basis: 100%;
  }

  .hits {
    list-style: none;
    margin: 0;
    /* The list's edges line up with the page's title. */
    padding: 0 var(--mica-space-4);
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .key {
    color: var(--mica-on-surface-variant);
  }

  .more {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
    padding: var(--mica-space-3) var(--mica-space-4);
  }
</style>
