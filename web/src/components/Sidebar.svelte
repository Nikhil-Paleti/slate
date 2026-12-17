<script lang="ts">
  import { untrack } from 'svelte';
  import { Button, Icon, Menu, NavItem, NavSection, Sidebar, StatusDot, StatusIcon, Switcher, colorShades, iconPath, type DotState, type IconName } from 'mica';
  import '../lib/glyphs';
  import { MOD } from '../lib/keys';
  import { interestHue } from '../lib/interests';
  import { newMenu } from '../lib/palette';
  import { spaceItems, spaceMenuActions } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest, Project } from '../lib/types';
  import type { SpaceChoice } from '../lib/view';
  import { VIEW_NAMES, projectColor, type ViewName } from '../lib/view';
  import RunningTimer from './RunningTimer.svelte';
  import WeekMeter from './WeekMeter.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sync = $derived(screen.session.sync);
  const VIEWS: ViewName[] = ['all', 'inbox', 'in_progress', 'due_soon', 'agents'];
  /** Views whose count is work waiting on the person; the rest show none. */
  const WAITING: ViewName[] = ['inbox', 'due_soon', 'agents'];
  /** In progress uses the status's own icon; the rest draw from the icon set. */
  const VIEW_ICONS: Record<Exclude<ViewName, 'in_progress'>, IconName> = {
    all: 'list',
    inbox: 'inbox',
    due_soon: 'clock',
    agents: 'bot',
  };
  /** Habits still to do today. */
  const habitsLeft = $derived(
    [...screen.habitStats.values()].filter((s) => s.today.due && !s.today.done && !s.today.skipped).length,
  );
  const spaces = $derived(spaceItems(screen.spaces));
  const spaceActions = $derived(spaceMenuActions(ui));
  /** The spaces whose week shows: the one showing, or each under All. */
  const weekSpaces = $derived(
    screen.space === 'all' ? screen.spaces.map((s) => s.id) : screen.space ? [screen.space] : [],
  );
  /** Interests in the space showing, active then someday; archived ones stay off. */
  const interests = $derived(screen.spaceInterests.filter((i) => i.state !== 'archived'));
  /** Each interest's projects here, nested under it. */
  const nested = $derived.by(() => {
    const shown = new Set(interests.map((i) => i.id));
    const out = new Map<string, typeof screen.projects>();
    for (const p of screen.projects) {
      if (!p.interest_id || !shown.has(p.interest_id)) continue;
      out.set(p.interest_id, [...(out.get(p.interest_id) ?? []), p]);
    }
    return out;
  });
  /** Projects not nested under an interest shown here: at the top level, below the interests. */
  const looseProjects = $derived(screen.projects.filter((p) => !p.interest_id || !nested.has(p.interest_id)));
  /** The project showing, highlighted; its interest opens so its row is in sight. */
  const current = $derived(ui.page === 'tasks' ? ui.project : null);
  // Only when the project showing changes, so he can still fold that interest shut afterwards.
  $effect(() => {
    const id = current;
    untrack(() => {
      const interestId = screen.projects.find((p) => p.id === id)?.interest_id;
      if (interestId && nested.has(interestId) && ui.folded.includes(interestId)) ui.fold(interestId, false);
    });
  });
  const host = typeof location === 'undefined' ? 'slate' : location.host;

  const syncState = $derived(
    (
      {
        connecting: { state: 'busy', text: 'Connecting…' },
        online: { state: 'ok', text: `Synced to ${host}` },
        offline: { state: 'warn', text: 'Offline. Changes are kept here.' },
        'signed-out': { state: 'busy', text: 'Signing you in again…' },
      } satisfies Record<typeof sync.connection, { state: DotState; text: string }>
    )[sync.connection],
  );
</script>

{#snippet projectItem(project: Project)}
  <NavItem label={project.name} active={current === project.id} onclick={() => ui.showProject(project.id)}>
    {#snippet icon()}
      <span class="hue" style:color={projectColor(project.id)}><Icon name="projects" /></span>
    {/snippet}
  </NavItem>
{/snippet}

{#snippet interestIcon(interest: Interest)}
  <span class="hue" style:color={colorShades(interestHue(interest)).text}>
    <Icon name={interest.icon && iconPath(interest.icon) ? interest.icon : 'target'} />
  </span>
{/snippet}

<Sidebar label="Sidebar">
  {#snippet header()}
    <RunningTimer {screen} />
    <Switcher label="Switch space" heading="Spaces" items={spaces} value={screen.space ?? undefined} actions={spaceActions} labels={{ empty: 'No spaces yet' }} onchange={(s: SpaceChoice) => ui.showSpace(s)} />
    <div class="new">
      <Menu label="New" items={newMenu(ui)}>
        {#snippet trigger(props)}
          <Button {...props as object}>
            {#snippet icon()}<Icon name="plus" />{/snippet}
            New
          </Button>
        {/snippet}
      </Menu>
    </div>
  {/snippet}

  <NavSection label="Search">
    <NavItem label="Search or jump" hint={[MOD, 'K']} onclick={() => (ui.palette = true)}>
      {#snippet icon()}<Icon name="search" />{/snippet}
    </NavItem>
  </NavSection>

  {#if weekSpaces.length}
    <NavSection title="This week">
      <div class="weeks">
        {#each weekSpaces as id (id)}<WeekMeter {screen} spaceId={id} />{/each}
      </div>
    </NavSection>
  {/if}

  <NavSection title="Views">
    {#each VIEWS as view (view)}
      <NavItem
        label={VIEW_NAMES[view]}
        active={!screen.project && ui.page === 'tasks' && ui.view === view}
        count={WAITING.includes(view) ? screen.counts[view] : undefined}
        onclick={() => ui.showView(view)}
      >
        {#snippet icon()}
          {#if view === 'in_progress'}
            <StatusIcon status="in_progress" label="" size={16} />
          {:else}
            <Icon name={VIEW_ICONS[view]} class={view === 'agents' && screen.counts.agents > 0 ? 'agents' : ''} />
          {/if}
        {/snippet}
      </NavItem>
    {/each}
    <NavItem label="Habits" active={ui.page === 'habits'} count={habitsLeft} onclick={() => ui.showHabits()}>
      {#snippet icon()}<Icon name="repeat" />{/snippet}
    </NavItem>
  </NavSection>

  <NavSection title="Interests and projects">
    <NavItem label="All interests" active={ui.page === 'interests'} onclick={() => ui.showInterests()}>
      {#snippet icon()}<Icon name="compass" />{/snippet}
    </NavItem>
    <NavItem label="All projects" active={ui.page === 'projects' && !ui.project} onclick={() => ui.showProjects()}>
      {#snippet icon()}<Icon name="projects" />{/snippet}
    </NavItem>
    {#each interests as interest (interest.id)}
      {@const projects = nested.get(interest.id)}
      {#if projects}
        <NavItem
          class={interest.state === 'someday' ? 'someday' : undefined}
          label={interest.name}
          active={ui.page === 'interest' && ui.interest === interest.id}
          onclick={() => ui.showInterest(interest.id)}
          open={!ui.folded.includes(interest.id)}
          ontoggle={(open) => ui.fold(interest.id, !open)}
          toggleLabel="Projects in {interest.name}"
        >
          {#snippet icon()}{@render interestIcon(interest)}{/snippet}
          {#each projects as project (project.id)}{@render projectItem(project)}{/each}
        </NavItem>
      {:else}
        <NavItem
          class={interest.state === 'someday' ? 'someday' : undefined}
          label={interest.name}
          active={ui.page === 'interest' && ui.interest === interest.id}
          onclick={() => ui.showInterest(interest.id)}
        >
          {#snippet icon()}{@render interestIcon(interest)}{/snippet}
        </NavItem>
      {/if}
    {/each}
    {#each looseProjects as project (project.id)}{@render projectItem(project)}{/each}
  </NavSection>

  {#snippet footer()}
    <div class="foot">
      <StatusDot class="sync" size="sm" live state={syncState.state} label={syncState.text} />
      <Button variant="ghost" size="sm" label="Settings" onclick={() => (ui.settings = true)}>
        {#snippet icon()}<Icon name="settings" size="sm" />{/snippet}
      </Button>
    </div>
  {/snippet}
</Sidebar>

<style>
  /* The agents view's bot takes the agent colour while it has changes to look at. */
  :global(.mica-icon.agents) {
    color: var(--agent);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .foot :global(.sync) {
    flex: 1;
    padding-left: 10px;
  }

  .hue {
    display: inline-flex;
  }

  /* Someday interests sit after the active ones, quieter. */
  :global(.mica-nav-item.someday > .mica-nav-item-row > .mica-nav-item-item),
  :global(.mica-nav-item.someday > .mica-nav-item-item) {
    opacity: 0.6;
  }

  .weeks {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
    padding: 0 10px;
  }

  .new {
    display: flex;
    flex-direction: column;
  }
</style>
