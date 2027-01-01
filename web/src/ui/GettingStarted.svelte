<script lang="ts" module>
  // A few first steps for someone new, below what is on Today for a week, or until they are hidden.
  import { settings, updateSettings, uses } from '../lib/settings.svelte'
  import { remembered, store } from '../lib/store.svelte'

  const WEEK_MS = 7 * 86_400_000
  /** Who had something on Today before. From then on, empty means done. */
  const begun = remembered<string>('begun', '')

  /** What someone did already that nothing else shows. */
  const steps = remembered<string>('first-steps', '')
  const stepName = (name: string) => `${store.user?.id}:${name}`
  const isDone = (name: string) => steps.value.split(' ').includes(stepName(name))
  export function finishStep(name: 'setup' | 'open' | 'import' | 'task' | 'project') {
    if (isStarting() && !isDone(name)) steps.value = `${steps.value} ${stepName(name)}`.trim()
  }

  export const isStarting = () => !!store.user && Date.now() - store.user.created_at < WEEK_MS && !settings().started
  export const hasBegun = () => begun.value === store.user?.id
  export const begin = () => {
    if (isStarting() && !hasBegun()) begun.value = store.user!.id
  }
</script>

<script lang="ts">
  import { openTasks, person } from '../lib/store.svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import { givesFocusBack } from '../lib/focus'
  import Mascot from './Mascot.svelte'
  import ProjectDialog from './ProjectDialog.svelte'

  let { onadd }: { onadd: () => void } = $props()

  let creating = $state(false)
  // Not what others wrote down in a shared project.
  const hasTask = $derived(openTasks().some((task) => task.created_by === store.user?.id))
  const own = $derived(store.projects.filter((project) => !project.is_inbox && project.owner_id === store.user?.id))
  /** What someone who was invited came for. */
  const shared = $derived(store.projects.find((project) => !project.is_inbox && !project.archived && project.owner_id !== store.user?.id))
  // These stay done when what someone tried is gone again.
  $effect(() => { if (hasTask) finishStep('task') })
  $effect(() => { if (own.length) finishStep('project') })

  interface Step { name: string; icon: IconName; done: boolean; title: string; text: string; to: string | (() => void) }
  const all = $derived.by(() => {
    const steps: Step[] = []
    const admin = store.user?.is_admin
    if (admin) steps.push({ name: 'setup', icon: 'settings', done: isDone('setup'), title: 'Set up your server', text: 'Its name, who can join, and a check of HTTPS, email and backups', to: '/setup' })
    if (shared) steps.push({ name: 'open', icon: 'users', done: isDone('open'), title: `Open ${shared.name}`, text: `${person(shared.id, shared.owner_id)?.name ?? 'Someone'} shares it with you, and changes show up for everyone in it`, to: `/project/${shared.id}` })
    steps.push(
      { name: 'task', icon: 'edit', done: hasTask || isDone('task'), title: 'Write down something to do', text: 'Dates work as you say them, like “call mom tomorrow 17:00”', to: onadd },
      { name: 'project', icon: 'list', done: own.length > 0 || isDone('project'), title: 'Give a bigger plan its own list', text: `For your home, a trip or work${uses('templates') ? ', empty or from a template' : ''}`, to: () => (creating = true) },
      { name: 'import', icon: 'upload', done: isDone('import'), title: 'Bring your tasks along', text: 'Import them from another app', to: '/settings/data' },
    )
    if (admin) steps.push({ name: 'invite', icon: 'share', done: Object.values(store.members).some((members) => members.length > 1), title: 'Invite your family or team', text: 'They get an account of their own, and you choose what to share', to: '/admin/people' })
    return steps
  })
  const left = $derived(all.filter(({ done }) => !done).length)
</script>

{#snippet about({ icon, done, title, text }: Step)}
  <span class="tile"><Icon name={done ? 'check' : icon} size={18} /></span>
  <span class="grow"><strong>{title}</strong>{#if done}<span class="visually-hidden">, done</span>{/if}<span class="small muted">{text}</span></span>
  <span class="go"><Icon name="right" size={16} /></span>
{/snippet}

<section aria-labelledby="getting-started" {@attach givesFocusBack}>
  <header class="row">
    <Mascot mood={left ? 'hello' : 'happy'} size={56} />
    <div class="grow">
      <h2 id="getting-started">A good place to start</h2>
      <p class="small muted">{left ? 'A few things to try, in any order. Hide this once you know your way around.' : 'That’s all of them, well done!'}</p>
    </div>
    <button type="button" class="icon-btn" aria-label="Hide these steps" title="Hide" onclick={() => updateSettings({ started: true })}><Icon name="close" size={16} /></button>
  </header>
  <ul>
    {#each all as step (step.name)}
      <li class={{ done: step.done }}>
        {#if typeof step.to === 'string'}<a href={step.to}>{@render about(step)}</a>
        {:else}<button type="button" onclick={step.to}>{@render about(step)}</button>{/if}
      </li>
    {/each}
  </ul>
</section>
{#if creating}<ProjectDialog onclose={() => (creating = false)} />{/if}

<style>
  /* Looks like a tour rather than a list, as these aren't tasks. */
  section { margin: 40px 0 0; padding: 16px; border-radius: 18px; background: var(--accent-soft); }
  header { gap: 14px; align-items: center; padding: 0 0 14px 4px; }
  header .icon-btn { align-self: flex-start; }
  h2 { font-size: 17px; }
  p { margin: 2px 0 0; }
  ul { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(270px, 100%), 1fr)); gap: 8px; list-style: none; margin: 0; padding: 0; }
  li:last-child:nth-child(odd) { grid-column: 1 / -1; }
  li > :is(a, button) { display: flex; align-items: center; gap: 12px; width: 100%; height: 100%; padding: 12px; border-radius: 12px; background: var(--bg-raised); color: inherit; text-align: left; text-decoration: none; }
  li > :is(a, button):hover { background: var(--bg-hover); }
  strong { display: block; font-weight: 600; }
  .tile { display: grid; place-items: center; flex: none; width: 36px; height: 36px; border-radius: 10px; background: var(--accent-soft); color: var(--accent); }
  .go { flex: none; color: var(--muted); }
  .done > :is(a, button) { background: none; box-shadow: inset 0 0 0 1px var(--line); }
  .done strong { font-weight: 500; color: var(--muted); }
  .done .tile { background: none; }
</style>
