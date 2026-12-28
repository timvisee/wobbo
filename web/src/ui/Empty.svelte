<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte'

  let { icon, title, text }: { icon: IconName; title: string; text?: string } = $props()
</script>

<div>
  <span><Icon name={icon} size={30} /></span>
  <h2>{title}</h2>
  {#if text}<p class="muted">{text}</p>{/if}
</div>

<style>
  div { display: grid; justify-items: center; gap: 6px; padding: 64px 20px; text-align: center; }
  span { display: grid; place-items: center; width: 68px; height: 68px; margin-bottom: 8px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
  h2 { font-size: 17px; }
  p { max-width: 340px; text-wrap: balance; }
</style>
