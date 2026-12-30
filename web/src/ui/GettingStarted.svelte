<script lang="ts" module>
  // A few first steps for someone new, on Today as long as it is empty.
  import { settings, updateSettings, uses } from '../lib/settings.svelte'
  import { remembered, store } from '../lib/store.svelte'

  const WEEK_MS = 7 * 86_400_000
  /** Who had something on Today before. From then on, empty means done. */
  const begun = remembered<string>('begun', '')

  /** What someone did already that nothing else shows. */
  const steps = remembered<string>('first-steps', '')
  const stepName = (name: string) => `${store.user?.id}:${name}`
  const isDone = (name: string) => steps.value.split(' ').includes(stepName(name))
  export function finishStep(name: 'setup' | 'open' | 'import') {
    if (isStarting() && !isDone(name)) steps.value = `${steps.value} ${stepName(name)}`.trim()
  }

  export const isStarting = () =>
    !!store.user && Date.now() - store.user.created_at < WEEK_MS && !settings().started && begun.value !== store.user.id
  export const begin = () => {
    if (isStarting()) begun.value = store.user!.id
  }
</script>

<script lang="ts">
  import { openTasks, person } from '../lib/store.svelte'
  import Icon from './Icon.svelte'
  import Mascot from './Mascot.svelte'
  import ProjectDialog from './ProjectDialog.svelte'

  let { onadd }: { onadd: () => void } = $props()

  let creating = $state(false)
  // Not what others wrote down in a shared project.
  const hasTask = $derived(openTasks().some((task) => task.created_by === store.user?.id))
  const own = $derived(store.projects.filter((project) => !project.is_inbox && project.owner_id === store.user?.id))
  /** What someone who was invited came for. */
  const shared = $derived(store.projects.find((project) => !project.is_inbox && !project.archived && project.owner_id !== store.user?.id))
</script>

{#snippet about(done: boolean, title: string, text: string)}
  <span class={['mark', { done }]}>{#if done}<Icon name="check" size={14} />{/if}</span>
  <span><strong>{title}</strong>{#if done}<span class="visually-hidden">, done</span>{/if}<span class="small muted">{text}</span></span>
{/snippet}

<section aria-labelledby="getting-started">
  <header class="row">
    <Mascot mood="hello" size={52} />
    <h2 id="getting-started" class="grow">A good place to start</h2>
    <button type="button" class="icon-btn" aria-label="Hide these steps" title="Hide" onclick={() => updateSettings({ started: true })}><Icon name="close" size={16} /></button>
  </header>
  <ul>
    {#if store.user?.is_admin}
      <li><a href="/setup">{@render about(isDone('setup'), 'Set up your server', 'Its name, who can join, and a check of HTTPS, email and backups')}</a></li>
    {/if}
    {#if shared}
      <li><a href="/project/{shared.id}">{@render about(isDone('open'), `Open ${shared.name}`, `${person(shared.id, shared.owner_id)?.name ?? 'Someone'} shares it with you, and changes show up for everyone in it`)}</a></li>
    {/if}
    <li><button type="button" onclick={onadd}>{@render about(hasTask, 'Write down something to do', 'Dates work as you say them, like “call mom tomorrow 17:00”')}</button></li>
    <li><button type="button" onclick={() => (creating = true)}>{@render about(own.length > 0, 'Give a bigger plan its own list', `For your home, a trip or work${uses('templates') ? ', empty or from a template' : ''}`)}</button></li>
    <li><a href="/settings/data">{@render about(isDone('import'), 'Bring your tasks along', 'Import them from another app')}</a></li>
    {#if store.user?.is_admin}
      <li><a href="/admin/people">{@render about(Object.values(store.members).some((members) => members.length > 1), 'Invite your family or team', 'They get an account of their own, and you choose what to share')}</a></li>
    {/if}
  </ul>
</section>
{#if creating}<ProjectDialog onclose={() => (creating = false)} />{/if}

<style>
  section { max-width: 520px; margin: 36px auto 0; padding: 14px 10px 10px; border: 1px solid var(--line); border-radius: 14px; }
  header { gap: 12px; padding: 0 4px 6px 8px; }
  h2 { font-size: 17px; }
  ul { list-style: none; margin: 0; padding: 0; }
  li > :is(a, button) { display: flex; align-items: flex-start; gap: 12px; width: 100%; padding: 10px 12px; border-radius: 9px; color: inherit; text-align: left; text-decoration: none; }
  li > :is(a, button):hover { background: var(--bg-hover); }
  strong { display: block; font-weight: 600; }
  strong:has(+ .visually-hidden) { font-weight: 400; color: var(--muted); }
  .mark { display: grid; place-items: center; flex: none; width: 20px; height: 20px; margin-top: 1px; border: 1.5px solid var(--accent); border-radius: 50%; }
  .done { background: var(--accent); color: var(--on-accent); }
</style>
