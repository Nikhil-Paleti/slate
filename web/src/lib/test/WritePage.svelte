<script lang="ts">
  // The page a description is written on with a device's pictures around it, for tests.
  import type { ComponentProps } from 'svelte';
  import PageText from '../../components/PageText.svelte';
  import type { Pictures } from '../pictures.svelte';
  import { providePictures } from '../show-pictures.svelte';

  let { pictures, ...rest }: ComponentProps<typeof PageText> & { pictures?: Pictures } = $props();
  // svelte-ignore state_referenced_locally
  if (pictures) providePictures(pictures);
</script>

<PageText {...rest} />
