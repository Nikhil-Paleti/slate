<script lang="ts">
  // One of the small words under a row in a task's details: "Add time".
  import { Button } from 'mica';
  import type { Snippet } from 'svelte';

  let { onclick, children }: { onclick: () => void; children: Snippet } = $props();
</script>

<Button variant="ghost" size="sm" {onclick}>{@render children()}</Button>
