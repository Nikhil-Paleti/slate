<script lang="ts">
  // Interests with their projects nested under them, folding open or shut,
  // then the projects with no interest under a heading of their own. A
  // project wears its interest's color. The sidebar's section, and on the
  // phone the Interests tab's list.
  import { untrack } from 'svelte';
  import { Icon, NavItem, NavSection, colorShades, iconPath } from 'mica';
  import '../lib/glyphs';
  import { interestHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest, Project } from '../lib/types';
  import { projectColor } from '../lib/view';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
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
  /** A project wears its interest's color, so it reads as part of it; one with none keeps its own. */
  function projectHue(p: Project): string {
    const interest = p.interest_id ? screen.session.replica.interests.get(p.interest_id) : undefined;
    return interest && !interest.deleted ? colorShades(interestHue(interest)).text : projectColor(p.id);
  }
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
</script>

{#snippet projectItem(project: Project)}
  <NavItem label={project.name} active={current === project.id} onclick={() => ui.showProject(project.id)}>
    {#snippet icon()}
      <span class="hue" style:color={projectHue(project)}><Icon name="projects" /></span>
    {/snippet}
  </NavItem>
{/snippet}

{#snippet interestIcon(interest: Interest)}
  <span class="hue" style:color={colorShades(interestHue(interest)).text}>
    <Icon name={interest.icon && iconPath(interest.icon) ? interest.icon : 'target'} />
  </span>
{/snippet}

<NavSection title="Interests and projects">
  {#if !phone}
    <NavItem label="All interests" active={ui.page === 'interests'} onclick={() => ui.showInterests()}>
      {#snippet icon()}<Icon name="compass" />{/snippet}
    </NavItem>
  {/if}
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
  {#if !interests.length}
    {#each looseProjects as project (project.id)}{@render projectItem(project)}{/each}
  {/if}
</NavSection>
<!-- Under interests, the projects with none get a heading of their own, so
     nothing reads as one more interest. -->
{#if interests.length && looseProjects.length}
  <NavSection title="Other projects">
    {#each looseProjects as project (project.id)}{@render projectItem(project)}{/each}
  </NavSection>
{/if}

<style>
  .hue {
    display: inline-flex;
  }

  /* Someday interests sit after the active ones, quieter. */
  :global(.mica-nav-item.someday > .mica-nav-item-row > .mica-nav-item-item),
  :global(.mica-nav-item.someday > .mica-nav-item-item) {
    opacity: 0.6;
  }
</style>
