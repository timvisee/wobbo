<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte'
  import Mascot, { type Mood } from './Mascot.svelte'

  /** With a mood it shows the mascot, for moments that deserve it. */
  interface Props { icon?: IconName; mood?: Mood; title: string; text?: string }
  let { icon, mood = icon === 'offline' ? 'sleepy' : undefined, title, text }: Props = $props()
</script>

<div>
  {#if mood}<Mascot {mood} />{:else if icon}<span><Icon name={icon} size={30} /></span>{/if}
  <h2>{title}</h2>
  {#if text}<p class="muted">{text}</p>{/if}
</div>

<style>
  div { display: grid; justify-items: center; gap: 6px; padding: 64px 20px; text-align: center; }
  span { display: grid; place-items: center; width: 68px; height: 68px; margin-bottom: 8px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
  h2 { font-size: 17px; }
  p { max-width: 340px; text-wrap: balance; }
</style>
