<script lang="ts" module>
  import { readable } from '../lib/color'
  import { COLORS } from '../lib/palette'

  /** Dark enough for the white letters on it. */
  const shades = Object.values(COLORS).map((color) => readable(color, '#ffffff', 4.5))
</script>

<script lang="ts">

  let { id, name, size = 22 }: { id: string; name: string; size?: number } = $props()

  const initials = $derived(
    name.split(/\s+/).filter(Boolean).map((word) => [...word][0]).filter((_, i, all) => i === 0 || i === all.length - 1).join('').toUpperCase(),
  )
  // The end of the ID is random, the start is a timestamp.
  const background = $derived(shades[(parseInt(id.slice(-4), 16) || 0) % 10])
</script>

<span class="avatar" title={name} style:--color={background} style:width="{size}px" style:height="{size}px" style:font-size="{size * 0.42}px">
  <span aria-hidden="true">{initials}</span><span class="visually-hidden">{name}</span>
</span>

<style>
  /* Dark enough for the white letters. */
  .avatar { background: oklch(from var(--color) min(l, 0.55) c h); display: inline-grid; place-items: center; flex: none; border-radius: 50%; color: #fff; font-weight: 700; line-height: 1; position: relative; }
</style>
