<script lang="ts">
  // "3/8" with a small bar on list rows and cards: how many of the tasks it's
  // related to are done, drawn as a checklist's count is.
  import { ProgressCount } from 'mica';
  import type { Progress } from '../lib/view';

  let { progress }: { progress: Progress } = $props();
</script>

<ProgressCount
  value={progress.done}
  max={progress.total}
  label="Related tasks: {progress.done} of {progress.total} done"
/>
