<script lang="ts">
  // An interest's week, the one way slate draws it: hours in the last 7
  // days against its budget. Cards, the Interests page and the interest
  // page all use this, as the sidebar uses WeekMeter.
  import { CapacityMeter } from 'mica';
  import { hoursText } from '../lib/interests';

  let {
    value,
    limit,
    label = 'This week',
    size = 'md',
  }: { value: number; limit: number | undefined; label?: string; size?: 'sm' | 'md' } = $props();
</script>

<CapacityMeter class="interest-week" {size} {label} {value} {limit} format={hoursText} />
