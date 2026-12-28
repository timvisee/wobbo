<script lang="ts">
  import { COLORS } from '../lib/theme.svelte'

  let { id, name, size = 22 }: { id: string; name: string; size?: number } = $props()

  const initials = $derived(
    name.split(/\s+/).filter(Boolean).map((word) => [...word][0]).filter((_, i, all) => i === 0 || i === all.length - 1).join('').toUpperCase(),
  )
  // The end of the ID is random, the start is a timestamp.
  const background = $derived(Object.values(COLORS)[(parseInt(id.slice(-4), 16) || 0) % 10])
</script>

<span class="avatar" title={name} style:background style:width="{size}px" style:height="{size}px" style:font-size="{size * 0.42}px">
  <span aria-hidden="true">{initials}</span><span class="visually-hidden">{name}</span>
</span>

<style>
  .avatar { display: inline-grid; place-items: center; flex: none; border-radius: 50%; color: #fff; font-weight: 700; line-height: 1; position: relative; }
</style>
