<script lang="ts">
  // Above a project's tasks: its pinned links, its description in full and its notes.
  import { editProject } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Project } from '../lib/types';
  import Description from './Description.svelte';
  import Notes from './Notes.svelte';
  import PinnedLinks from './PinnedLinks.svelte';

  let { screen, project }: { screen: Screen; project: Project } = $props();
  const replica = $derived(screen.session.replica);
</script>

<section class="project-header" aria-label="About {project.name}">
  <PinnedLinks {screen} owner={{ project_id: project.id }} />
  <Description text={project.description} placeholder="What it's for, in Markdown" onsave={(d) => editProject(replica, project, project.name, d)} />
  <Notes {screen} owner={{ project_id: project.id }} />
</section>

<style>
  .project-header {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
    padding: var(--mica-space-3) var(--mica-space-4);
    border-bottom: 1px solid var(--mica-line);
  }
</style>
