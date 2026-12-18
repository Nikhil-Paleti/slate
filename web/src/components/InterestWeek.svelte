<script lang="ts">
  // An interest's week, the one way slate draws it: hours in the last 7
  // days against its budget, in the interest's color. Cards, the Interests
  // page and the interest page all use this, as the sidebar uses WeekMeter.
  import { CapacityMeter } from 'mica';
  import { hoursText } from '../lib/interests';

  let {
    value,
    limit,
    color,
    label = 'This week',
    size = 'md',
  }: { value: number; limit: number | undefined; color?: string; label?: string; size?: 'sm' | 'md' } = $props();
</script>

<CapacityMeter class="interest-week" {size} {label} {value} {limit} {color} format={hoursText} />
