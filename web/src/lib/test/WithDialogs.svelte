<script lang="ts">
  // A page with the topic and space dialogs over it, as App puts them.
  import type { Component } from 'svelte';
  import TopicDialogs from '../../components/TopicDialogs.svelte';
  import type { Screen } from '../screen.svelte';

  let { page: Page, screen, ...rest }: { page: Component<any>; screen: Screen; [prop: string]: unknown } = $props();
</script>

<Page {screen} {...rest} />
{#if screen.ui.ask}
  {#key screen.ui.ask}<TopicDialogs {screen} ask={screen.ui.ask} />{/key}
{/if}
