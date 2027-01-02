<script lang="ts">
  // Tells that this account is for a demo, and when it ends.
  import { timeLeft } from '../lib/demo'
  import { format, localDate } from '../lib/dates'
  import { askFirst } from '../lib/question.svelte'
  import { store } from '../lib/store.svelte'
  import { request, synchronize } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import Icon from './Icon.svelte'
  import Popover from './Popover.svelte'

  let { until }: { until: number } = $props()
  let now = $state(Date.now())
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 15_000)
    return () => clearInterval(timer)
  })
  // The server knows that it ended, which signs out.
  const over = $derived(now > until)
  $effect(() => { if (over) void synchronize() })
  const end = $derived(new Date(until))
  const day = $derived(localDate(until) === store.today ? 'today' : format(localDate(until), { weekday: 'long', day: 'numeric', month: 'long' }))

  async function remove() {
    if (!(await askFirst({ title: 'Delete this demo now?', text: 'With everything in it, on all of your devices. This can’t be undone.', button: 'Delete demo', danger: true }))) return
    if (await request('POST', '/me/delete', { email: store.user!.email })) toast('Your demo is deleted')
  }
</script>

<Popover class="demo-pill">
  {#snippet button()}<Icon name="clock" size={14} /><span>Demo · {timeLeft(until, now, true)} left</span>{/snippet}
  {#snippet children(close)}
    <div class="about">
      <strong>This is a demo account</strong>
      <p>Try anything you like. In {timeLeft(until, now)}, {day} at {end.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}, it’s deleted with everything in it.</p>
      <a class="btn" href="/settings/account" onclick={close}>Use it on another device</a>
      <button type="button" class="btn danger" onclick={() => { close(); void remove() }}>Delete now…</button>
    </div>
  {/snippet}
</Popover>

<style>
  :global(.demo-pill) { display: flex; align-items: center; justify-content: center; gap: 7px; width: 100%; margin-bottom: 6px; padding: 5px 10px; border-radius: 99px; background: color-mix(in srgb, var(--soon) 18%, transparent); font-size: 13px; font-weight: 600; }
  :global(.demo-pill:hover) { background: color-mix(in srgb, var(--soon) 28%, transparent); }
  .about { display: grid; gap: 9px; width: 270px; max-width: 100%; padding: 12px; font-size: 14.5px; line-height: 1.45; }
  .about .btn { text-align: center; }
  .about a { margin-top: 3px; }
</style>
