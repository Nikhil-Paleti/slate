<script lang="ts">
  import { Button, Icon, Menu, NavItem, NavSection, ProgressRing, Sidebar, StatusDot, StatusIcon, Switcher, colorShades, iconPath, type DotState, type IconName } from 'mica';
  import '../lib/glyphs';
  import { MOD } from '../lib/keys';
  import { interestHue } from '../lib/interests';
  import { newMenu } from '../lib/palette';
  import { spaceItems, spaceMenuActions } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import type { SpaceChoice } from '../lib/view';
  import { VIEW_NAMES, projectColor, type ViewName } from '../lib/view';
  import RunningTimer from './RunningTimer.svelte';
  import WeekMeter from './WeekMeter.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sync = $derived(screen.session.sync);
  const VIEWS: ViewName[] = ['all', 'in_progress', 'due_soon', 'agents'];
  /** Views whose count is work waiting on the person; the rest show none. */
  const WAITING: ViewName[] = ['due_soon', 'agents'];
  /** In progress uses the status's own icon; the rest draw from the icon set. */
  const VIEW_ICONS: Record<Exclude<ViewName, 'in_progress'>, IconName> = { all: 'list', due_soon: 'clock', agents: 'bot' };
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
  /** Active interests in the space showing, each a jump to it. */
  const activeInterests = $derived(screen.spaceInterests.filter((i) => i.state === 'active'));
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

  <NavSection title="Interests">
    <NavItem label="All interests" active={ui.page === 'interests' && !ui.interest} onclick={() => ui.showInterests()}>
      {#snippet icon()}<Icon name="compass" />{/snippet}
    </NavItem>
    {#each activeInterests as interest (interest.id)}
      <NavItem label={interest.name} active={ui.page === 'interests' && ui.interest === interest.id} onclick={() => ui.showInterests(interest.id)}>
        {#snippet icon()}
          <span class="hue" style:color={colorShades(interestHue(interest)).text}>
            <Icon name={interest.icon && iconPath(interest.icon) ? interest.icon : 'target'} />
          </span>
        {/snippet}
      </NavItem>
    {/each}
  </NavSection>

  <NavSection title="Projects">
    <NavItem label="All projects" active={ui.page === 'projects' && !ui.project} onclick={() => ui.showProjects()}>
      {#snippet icon()}<Icon name="projects" />{/snippet}
    </NavItem>
    {#each screen.projects as project (project.id)}
      {@const p = screen.projectProgress.get(project.id)}
      <NavItem label={project.name} active={ui.project === project.id} onclick={() => ui.showProject(project.id)}>
        {#snippet icon()}
          <ProgressRing value={p?.done ?? 0} max={p?.total ?? 0} size={16} color={projectColor(project.id)} />
        {/snippet}
      </NavItem>
    {/each}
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
