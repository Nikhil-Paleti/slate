<script lang="ts">
  // Markdown with a device's pictures around it, for tests.
  import Markdown from '../../components/Markdown.svelte';
  import type { Pictures } from '../pictures.svelte';
  import { providePictures } from '../show-pictures.svelte';

  let { text, pictures }: { text: string; pictures?: Pictures } = $props();
  // svelte-ignore state_referenced_locally
  if (pictures) providePictures(pictures);
</script>

<Markdown {text} onchange={() => {}} />
