<script lang="ts">
  // "2/5" with a small bar on list rows and board cards for an issue with a
  // checklist: mica's ProgressCount, short form.
  import { ProgressCount } from 'mica';
  import type { Progress } from '../lib/view';

  let { progress }: { progress: Progress } = $props();
</script>

<ProgressCount
  done={progress.done}
  total={progress.total}
  label="Checklist {progress.done} of {progress.total} done"
/>
