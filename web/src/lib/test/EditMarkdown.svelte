<script lang="ts">
  // The description's box with a device's pictures around it, for tests.
  import MarkdownField from '../../components/MarkdownField.svelte';
  import type { Pictures } from '../pictures.svelte';
  import { providePictures } from '../show-pictures.svelte';

  let { text, pictures, onsave, maxMb = null }: { text: string; pictures?: Pictures; onsave: (text: string) => void; maxMb?: number | null } = $props();
  // svelte-ignore state_referenced_locally
  if (pictures) providePictures(pictures);
</script>

<MarkdownField {text} {onsave} {maxMb} />
