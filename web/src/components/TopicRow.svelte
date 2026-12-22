<script lang="ts">
  // One topic in a list: how far along it is, the other areas it's in, and
  // its menu. The folder wears the main area's color, as in the sidebar.
  import { Button, Icon, ListRow, Menu } from 'mica';
  import type { Snippet } from 'svelte';
  import { topicAreas } from '../lib/areas';
  import { closedStatus } from '../lib/archive';
  import { projectHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { formatLength } from '../lib/time';
  import { topicMenu } from '../lib/topic-menus';
  import type { Interest, Project } from '../lib/types';
  import { PROJECT_STATUS_NAMES, firstLine, percent } from '../lib/view';

  let {
    screen,
    topic,
    area,
    dragId,
    leading: before,
    onclick = () => screen.ui.showProject(topic.id),
    selected = false,
  }: {
    screen: Screen;
    topic: Project;
    /** The area it's listed under: the row names the others. */
    area?: Interest;
    dragId?: string;
    /** Before the folder, like a box to tick. */
    leading?: Snippet;
    onclick?: () => void;
    selected?: boolean;
  } = $props();
  const p = $derived(screen.projectProgress.get(topic.id) ?? { done: 0, total: 0 });
  const tracked = $derived(screen.projectTimeOf(topic));
  const others = $derived(
    area ? topicAreas(topic, screen.session.replica).filter((a) => a.id !== area.id && a.state !== 'archived') : [],
  );
  const space = $derived(screen.space === 'all' ? screen.spaces.find((s) => s.id === topic.space_id)?.name : undefined);
</script>

<ListRow class="topic" {onclick} {dragId} {selected} current={false} muted={closedStatus(topic.status)}>
  {#snippet leading()}
    {@render before?.()}
    <Icon name="projects" size="lg" color={projectHue(screen.session.replica, topic)} />
  {/snippet}
  <span class="name">{topic.name}</span>
  {#snippet description()}
    {#if topic.status !== 'active'}<span class="status">{PROJECT_STATUS_NAMES[topic.status]}</span> ·{/if}
    {#if space}{space} ·{/if}
    <span class="nums">
      {#if p.total}{percent(p)}% · {p.done} of {p.total} done{:else}No tasks yet{/if}{#if tracked > 0}{' · '}{formatLength(
          tracked,
        )} tracked{/if}
    </span>
    {#if others.length}· Also in {others.map((a) => a.name).join(' and ')}{/if}
    <!-- After the numbers, so a narrow row cuts the description, not how far along it is. -->
    {#if topic.description}· <span class="desc">{firstLine(topic.description)}</span>{/if}
  {/snippet}
  {#snippet end()}
    <Menu label="Actions for {topic.name}" items={topicMenu(screen, topic)} align="end">
      {#snippet trigger(props)}
        <Button {...props as object} variant="ghost" size="sm" label="More for {topic.name}">
          {#snippet icon()}<Icon name="more" />{/snippet}
        </Button>
      {/snippet}
    </Menu>
  {/snippet}
</ListRow>
