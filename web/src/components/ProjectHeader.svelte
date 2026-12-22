<script lang="ts">
  // Above a project's notes: its description in full.
  import { editProject } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Project } from '../lib/types';
  import Description from './Description.svelte';

  let { screen, project }: { screen: Screen; project: Project } = $props();
  const replica = $derived(screen.session.replica);
</script>

<section class="project-header" aria-label="About {project.name}">
  <Description text={project.description} placeholder="What it's for, in Markdown" onsave={(d) => editProject(replica, project, project.name, d)} />
</section>

<style>
  .project-header {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
    padding: var(--mica-space-3) var(--mica-space-4);
    border-bottom: 1px solid var(--mica-outline-variant);
  }
</style>
