<script lang="ts">
  // A small meter for how much it's time to do something again.
  import type { Ripeness } from '../lib/chores'

  let { phase, level }: Ripeness = $props()
</script>

<i class={['ripeness', phase]} aria-hidden="true"><b style:width="{Math.max(12, level * 100)}%"></b></i>

<style>
  i { display: inline-block; flex: none; width: 30px; height: 6px; border-radius: 3px; overflow: hidden; background: var(--line); }
  b { display: block; height: 100%; border-radius: 3px; background: var(--p4); }
  .good b { background: var(--accent); }
  .late b { background: var(--soon); }
</style>
