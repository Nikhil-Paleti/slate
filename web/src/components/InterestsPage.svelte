<script lang="ts">
  // His interests: the active ones as cards with their week, the Someday
  // ones as rows, and Archive folded away. Beside them, how the last seven
  // days went across the active ones. A card or row opens the interest;
  // New interest adds one, active or to Someday as he picks. On the phone
  // it is the sidebar's list instead: each interest with its projects, then
  // the projects with no interest, and Archive below.
  import { keyHint } from '../lib/keyboard.svelte';
  import {
    Badge,
    BarList,
    Button,
    Card,
    Dialog,
    EmptyState,
    Icon,
    IconChip,
    ListGroup,
    ListRow,
    Menu,
    PageHeader,
    Sparkbars,
    StatusIcon,
    TextField,
    formatDuration,
    iconPath,
    type BarItem,
    type MenuItem,
  } from 'mica';
  import { budgetIn, budgetTotal, createInterest, hoursText, interestHue, setInterestState, type Facts } from '../lib/interests';
  import { CREATE_KEYS } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest } from '../lib/types';
  import { overIfActive } from '../lib/week';
  import InterestsNav from './InterestsNav.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const uid = $props.id();

  const active = $derived(screen.spaceInterests.filter((i) => i.state === 'active'));
  const someday = $derived(screen.spaceInterests.filter((i) => i.state === 'someday'));
  const archived = $derived(screen.spaceInterests.filter((i) => i.state === 'archived'));
  let hideArchive = $state(true);

  const factsOf = (i: Interest): Facts | undefined => screen.interestFacts.get(i.id);

  /**
   * What starting it does to the weeks, muted at the end of Start now: how
   * far past his hours it puts them, else the hours it adds. Only a hint;
   * Start now always works.
   */
  function startHint(i: Interest): string | undefined {
    const over = overIfActive(replica, i, screen.day, screen.now.getTime()).reduce((n, o) => n + o.over, 0);
    if (over) return `${formatDuration(over)} over`;
    const adds = budgetTotal(i);
    return adds ? `+${formatDuration(adds)} a week` : undefined;
  }

  const menuFor = (i: Interest): MenuItem[] =>
    i.state === 'archived'
      ? [{ label: 'Bring back to Someday', onselect: () => setInterestState(replica, i, 'someday') }]
      : [
          { label: 'Start now', hint: startHint(i), onselect: () => setInterestState(replica, i, 'active') },
          { separator: true },
          { label: 'Archive', onselect: () => setInterestState(replica, i, 'archived') },
        ];
  const iconOf = (i: Interest) => (i.icon && iconPath(i.icon) ? i.icon : undefined);
  const initial = (i: Interest) => i.name.trim().slice(0, 1).toUpperCase();
  const spaceKeys = (f: Facts | undefined) =>
    screen.spaces.filter((s) => f?.spaces.includes(s.id)).map((s) => s.key);

  let adding = $state(false);
  let name = $state('');
  let why = $state('');

  // New interest from anywhere lands here.
  $effect(() => {
    if (ui.creating !== 'interest') return;
    ui.creating = null;
    startAdding();
  });

  function startAdding() {
    name = '';
    why = '';
    adding = true;
  }

  function add(start: boolean) {
    const made = createInterest(replica, replica.interests.values(), name, why, start);
    if (!made) return;
    adding = false;
    ui.showInterest(made.id);
  }

  function onsubmit(e: SubmitEvent) {
    e.preventDefault();
    add(true);
  }

  /** The last seven days on each active interest, split by space when showing all. */
  const weekItems = $derived.by<BarItem[]>(() => {
    const first = screen.spaces[0]?.id;
    return active.map((i) => {
      const f = factsOf(i);
      const ms = f?.weekMs ?? 0;
      const parts = screen.spaces
        .map((s) => ({ name: s.name.toLowerCase(), ms: f?.weekBySpace.get(s.id) ?? 0 }))
        .filter((p) => p.ms > 0);
      const split = screen.space === 'all' && parts.length > 1 && first ? (f?.weekBySpace.get(first) ?? 0) : undefined;
      return {
        id: i.id,
        label: i.name,
        value: ms,
        split,
        detail: split !== undefined ? parts.map((p) => `${hoursText(p.ms)} ${p.name}`).join(', ') : undefined,
        color: interestHue(i),
        limit: budgetIn(i, screen.space ?? 'all'),
        note: f?.quietDays ? `Nothing in ${f.quietDays} days` : undefined,
        noteColor: f?.quietDays ? 'warn' : undefined,
      };
    });
  });
  const weekTotal = $derived(weekItems.reduce((n, item) => n + item.value, 0));
  const byId = $derived(new Map(active.map((i) => [i.id, i])));
</script>

{#snippet chip(i: Interest, size: 'sm' | 'md')}
  <IconChip icon={iconOf(i)} color={interestHue(i)} {size}>
    {#if !iconOf(i)}{initial(i)}{/if}
  </IconChip>
{/snippet}

{#snippet keys(f: Facts | undefined)}
  {#if screen.space === 'all'}
    {#each spaceKeys(f) as key (key)}<Badge mono variant="outline" size="sm">{key}</Badge>{/each}
  {/if}
{/snippet}

{#snippet card(i: Interest)}
  {@const f = factsOf(i)}
  <Card
    element="li"
    class="interest"
    label={i.name}
    color={interestHue(i)}
    onclick={() => ui.showInterest(i.id)}
    data-interest={i.id}
  >
    <div class="top">
      {@render chip(i, 'md')}
      <div class="title">
        <div class="name">{i.name}</div>
        {#if i.why}<div class="why">{i.why}</div>{/if}
      </div>
    </div>
    <div class="week">
      <div class="hours"><b>{hoursText(f?.weekMs ?? 0)}</b> this week</div>
      <Sparkbars
        values={f?.weeks ?? []}
        limit={budgetIn(i, screen.space ?? 'all')}
        label="Hours on {i.name}, last 8 weeks"
        color={interestHue(i)}
        format={hoursText}
      />
    </div>
    {#if f?.next}
      <div class="next">
        <StatusIcon status={f.next.status} label="" size={14} />
        <span class="key">{screen.key(f.next)}</span>
        <span class="task">{f.next.title}</span>
      </div>
    {/if}
    <div class="foot">
      <span>{f?.projects.length ?? 0} {f?.projects.length === 1 ? 'project' : 'projects'}</span>
      {#if f?.habits.length}<span>· {f.habits.length} {f.habits.length === 1 ? 'habit' : 'habits'}</span>{/if}
      {@render keys(f)}
      {#if f?.quietDays}<span class="quiet">Nothing in {f.quietDays} days</span>{/if}
    </div>
  </Card>
{/snippet}

{#snippet row(i: Interest)}
  {@const f = factsOf(i)}
  <ListRow class="interest-row" onclick={() => ui.showInterest(i.id)} muted={i.state === 'archived'}>
    {#snippet leading()}{@render chip(i, 'sm')}{/snippet}
    <span class="name">{i.name}</span>
    {#snippet description()}
      {#if i.why}{i.why}{:else}{f?.openTasks ?? 0} open tasks{/if}
    {/snippet}
    {#snippet end()}
      {@render keys(f)}
      <Menu label="Actions for {i.name}" items={menuFor(i)} align="end">
        {#snippet trigger(props)}
          <Button {...props as object} variant="ghost" size="sm" label="More for {i.name}">
            {#snippet icon()}<Icon name="more" size="sm" />{/snippet}
          </Button>
        {/snippet}
      </Menu>
    {/snippet}
  </ListRow>
{/snippet}

<main class="interests">
  <PageHeader title="Interests" breadcrumb={[{ label: screen.spaceName }]}>
    {#snippet actions()}
      <!-- The phone's New button, by the tab bar, already adds one. -->
      {#if !phone}<Button shortcut={keyHint(CREATE_KEYS.interest.join(' '))} onclick={startAdding}>New interest</Button>{/if}
    {/snippet}
  </PageHeader>

  {#if phone}
    <!-- The phone lists each interest with its projects under it, as the sidebar does. -->
    {#if !screen.spaceInterests.length}
      <EmptyState
        title="No interests yet"
        description="An interest is something you keep getting better at, like Rust or pickleball. Its projects, tasks and habits sit under it."
      />
    {/if}
    <div class="body">
      <div class="lists">
        <InterestsNav {screen} phone />
        {#if archived.length}
          <ListGroup title="Archive" count={archived.length} bind:collapsed={hideArchive}>
            {#each archived as i (i.id)}{@render row(i)}{/each}
          </ListGroup>
        {/if}
      </div>
    </div>
  {:else if !screen.spaceInterests.length}
    <EmptyState
      title="No interests yet"
      description="An interest is something you keep getting better at, like Rust or pickleball. Its projects, tasks and habits sit under it."
    >
      {#snippet action()}<Button variant="primary" onclick={startAdding}>New interest</Button>{/snippet}
    </EmptyState>
  {:else}
    <div class="body">
      <div class="lists">
        <section aria-labelledby="{uid}-active">
          <div class="head">
            <h2 id="{uid}-active">Active</h2>
          </div>
          {#if active.length}
            <ul class="cards">
              {#each active as i (i.id)}{@render card(i)}{/each}
            </ul>
          {:else}
            <EmptyState variant="inline" title="Nothing active here" description="Start one from Someday." />
          {/if}
        </section>
        {#if someday.length}
          <ListGroup title="Someday" count={someday.length} collapsible={false}>
            {#each someday as i (i.id)}{@render row(i)}{/each}
          </ListGroup>
        {/if}
        {#if archived.length}
          <ListGroup title="Archive" count={archived.length} bind:collapsed={hideArchive}>
            {#each archived as i (i.id)}{@render row(i)}{/each}
          </ListGroup>
        {/if}
      </div>

      {#if active.length}
        <aside class="this-week" aria-labelledby="{uid}-week">
          <h2 id="{uid}-week">This week</h2>
          <p class="sub">Last 7 days</p>
          <p class="total"><b>{hoursText(weekTotal)}</b> on {active.length} active {active.length === 1 ? 'interest' : 'interests'}</p>
          <BarList items={weekItems} label="Hours on each interest, last 7 days" format={hoursText}>
            {#snippet leading(item)}
              {@const i = byId.get(item.id)}
              {#if i}{@render chip(i, 'sm')}{/if}
            {/snippet}
          </BarList>
        </aside>
      {/if}
    </div>
  {/if}
</main>

<Dialog bind:open={adding} title="New interest" size="sm">
  <form id="{uid}-new" class="fields" {onsubmit}>
    <TextField label="Interest" bind:value={name} placeholder="Rust" autofocus />
    <TextField label="Why it matters" bind:value={why} placeholder="Write the server's hot paths myself" />
  </form>
  {#snippet footer()}
    <Button onclick={() => (adding = false)}>Cancel</Button>
    <Button disabled={!name.trim()} onclick={() => add(false)}>Add to Someday</Button>
    <Button variant="primary" type="submit" form="{uid}-new" disabled={!name.trim()}>Start it now</Button>
  {/snippet}
</Dialog>

<style>
  .interests {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
  }

  .body {
    display: flex;
    gap: var(--mica-space-6);
    padding: 0 var(--mica-space-6) var(--mica-space-6);
    align-items: flex-start;
  }

  .lists {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
  }

  .head {
    display: flex;
    align-items: center;
    gap: var(--mica-space-3);
    margin-bottom: var(--mica-space-3);
  }

  h2 {
    font-size: var(--mica-font-size-sm);
    font-weight: 600;
    color: var(--mica-text-2);
    margin: 0;
  }

  .cards {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: var(--mica-space-3);
  }

  .top {
    display: flex;
    gap: var(--mica-space-3);
    align-items: flex-start;
  }

  .title {
    flex: 1;
    min-width: 0;
  }

  .name {
    font-weight: 600;
  }

  .why {
    color: var(--mica-text-3);
    font-size: var(--mica-font-size-sm);
    margin-top: 2px;
  }

  .week {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    margin-top: var(--mica-space-3);
    color: var(--mica-text-3);
    font-size: var(--mica-font-size-sm);
  }

  .hours b {
    color: var(--mica-text);
    font-size: var(--mica-font-size-lg);
    font-variant-numeric: tabular-nums;
    margin-right: 4px;
  }

  .next {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    margin-top: var(--mica-space-3);
    font-size: var(--mica-font-size-sm);
    min-width: 0;
  }

  .key {
    color: var(--mica-text-3);
    font-family: var(--mica-font-mono);
    font-size: var(--mica-font-size-xs);
  }

  .task {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-1) var(--mica-space-2);
    margin-top: var(--mica-space-3);
    color: var(--mica-text-3);
    font-size: var(--mica-font-size-xs);
  }

  .quiet,
  .this-week {
    width: 300px;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .sub {
    margin: 0;
    color: var(--mica-text-3);
    font-size: var(--mica-font-size-sm);
  }

  .total {
    margin: var(--mica-space-2) 0;
    color: var(--mica-text-3);
  }

  .total b {
    color: var(--mica-text);
    font-size: var(--mica-font-size-xl);
    font-variant-numeric: tabular-nums;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
  }

  @media (max-width: 1100px) {
    .body {
      flex-direction: column;
    }

    .this-week {
      width: auto;
      align-self: stretch;
    }
  }
</style>
