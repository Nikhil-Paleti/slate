<script lang="ts">
  // Above a topic's notes: its description in full.
  import { editTopic } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Topic } from '../lib/types';
  import Description from './Description.svelte';

  let { screen, topic }: { screen: Screen; topic: Topic } = $props();
  const replica = $derived(screen.session.replica);
</script>

<section class="topic-header" aria-label="About {topic.name}">
  <Description text={topic.description} placeholder="What it's for, in Markdown" onsave={(d) => editTopic(replica, topic, topic.name, d)} />
</section>

<style>
  .topic-header {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
    padding: var(--mica-space-3) 0;
  }
</style>
