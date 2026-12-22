<script lang="ts">
  // Areas with their topics folded under them. A topic in several areas
  // shows under each, with a mark that says so, and wears its main area's
  // color. The sidebar's last section, and on the phone the Areas tab's list.
  import { untrack } from 'svelte';
  import { Button, Icon, Menu, NavItem, NavSection, colorShades, iconPath, type MenuItem } from 'mica';
  import '../lib/glyphs';
  import { topicAreas } from '../lib/areas';
  import { interestHue, projectHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest, Project } from '../lib/types';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  /** Active areas in the space showing. Someday ones are on the Areas page, which the phone's list is part of. */
  const areas = $derived(screen.spaceInterests.filter((i) => i.state === 'active' || (phone && i.state === 'someday')));
  /** The live areas each topic here is in, the main one first. */
  const areasOf = $derived(
    new Map(
      screen.projects.map((p) => [p.id, topicAreas(p, screen.session.replica).filter((a) => a.state !== 'archived')]),
    ),
  );
  const topicsIn = (area: Interest) => screen.projects.filter((p) => areasOf.get(p.id)!.some((a) => a.id === area.id));
  /** Topics made before every topic had an area: they wait to be put in one. */
  const unsorted = $derived(screen.projects.filter((p) => !areasOf.get(p.id)!.length));
  /** The topic showing, highlighted under each of its areas. */
  const current = $derived(ui.page === 'tasks' ? ui.project : null);
  // Its main area opens so its row is in sight: only when the topic changes,
  // so he can still fold it away afterwards.
  $effect(() => {
    const id = current;
    untrack(() => {
      const [main, ...rest] = id ? (areasOf.get(id) ?? []) : [];
      if (main && ![main, ...rest].some((a) => ui.unfolded.includes(a.id))) ui.unfold(main.id, true);
    });
  });
  /** Its area's page isn't in this list, so the row for all of them stands in. */
  const elsewhere = $derived(ui.page === 'interest' && !areas.some((a) => a.id === ui.interest));

  const add: MenuItem[] = [
    { label: 'New topic', onselect: () => ui.create('project') },
    { label: 'New area', onselect: () => ui.create('interest') },
  ];

  const alsoIn = (p: Project, area: Interest) =>
    `Also in ${areasOf
      .get(p.id)!
      .filter((a) => a.id !== area.id)
      .map((a) => a.name)
      .join(' and ')}`;
</script>

{#snippet topicItem(topic: Project, area?: Interest)}
  {#snippet also()}
    {@const text = alsoIn(topic, area!)}
    <span class="hue" title={text}><Icon name="link" size="lg" label={text} /></span>
  {/snippet}
  <NavItem
    label={topic.name}
    active={current === topic.id}
    onclick={() => ui.showProject(topic.id)}
    end={area && areasOf.get(topic.id)!.length > 1 ? also : undefined}
  >
    {#snippet icon(active)}
      <span class="hue" style:color={projectHue(screen.session.replica, topic)}><Icon name="projects" size="xl" filled={active} /></span>
    {/snippet}
  </NavItem>
{/snippet}

{#snippet areaIcon(area: Interest, active: boolean)}
  <span class="hue" style:color={colorShades(interestHue(area)).text}>
    <Icon name={area.icon && iconPath(area.icon) ? area.icon : 'target'} size="xl" filled={active} />
  </span>
{/snippet}

{#snippet newButton()}
  <Menu label="New area or topic" items={add} align="end">
    {#snippet trigger(props)}
      <Button {...props as object} variant="ghost" size="sm" label="New area or topic">
        {#snippet icon()}<Icon name="plus" />{/snippet}
      </Button>
    {/snippet}
  </Menu>
{/snippet}

<NavSection title="Areas" action={phone ? undefined : newButton}>
  {#if !phone}
    <NavItem label="All areas" active={ui.page === 'interests' || elsewhere} onclick={() => ui.showInterests()}>
      {#snippet icon(active)}<Icon name="compass" size="xl" filled={active} />{/snippet}
    </NavItem>
  {/if}
  <NavItem label="All topics" active={ui.page === 'projects'} onclick={() => ui.showProjects()}>
    {#snippet icon(active)}<Icon name="projects" size="xl" filled={active} />{/snippet}
  </NavItem>
  {#each areas as area (area.id)}
    {@const topics = topicsIn(area)}
    {@const open = { active: ui.page === 'interest' && ui.interest === area.id, onclick: () => ui.showInterest(area.id) }}
    {#if topics.length}
      <NavItem
        label={area.name}
        muted={area.state === 'someday'}
        {...open}
        open={ui.unfolded.includes(area.id)}
        ontoggle={(shown) => ui.unfold(area.id, shown)}
        toggleLabel="Topics in {area.name}"
      >
        {#snippet icon(active)}{@render areaIcon(area, active)}{/snippet}
        {#each topics as topic (topic.id)}{@render topicItem(topic, area)}{/each}
      </NavItem>
    {:else}
      <NavItem label={area.name} muted={area.state === 'someday'} {...open}>
        {#snippet icon(active)}{@render areaIcon(area, active)}{/snippet}
      </NavItem>
    {/if}
  {/each}
</NavSection>
{#if unsorted.length}
  <NavSection title="Not sorted yet">
    {#each unsorted as topic (topic.id)}{@render topicItem(topic)}{/each}
  </NavSection>
{/if}

<style>
  .hue {
    display: inline-flex;
  }
</style>
