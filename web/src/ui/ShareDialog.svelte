<script lang="ts">
  import { lookOf } from '../lib/looks.svelte'
  import { removeMember } from '../lib/actions'
  import { MANY, findPeople } from '../lib/people'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { membersOf, store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import type { Project } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import GuestLinks from './GuestLinks.svelte'
  import Icon from './Icon.svelte'
  import Invites from './Invites.svelte'
  import Modal from './Modal.svelte'
  import Popover from './Popover.svelte'

  let { project, onclose }: { project: Project; onclose: () => void } = $props()

  let tab = $state<'people' | 'links'>('people')
  let email = $state('')
  let query = $state('')
  let inviting = $state(false)
  const members = $derived(membersOf(project.id))
  const found = $derived(findPeople(members, query))
  const owner = $derived(project.owner_id === store.user?.id)

  /** People from other projects, who are likely to be meant again. */
  const known = $derived.by(() => {
    const others = new Map(Object.values(store.members).flat().map((member) => [member.id, member]))
    for (const { id } of members) others.delete(id)
    return [...others.values()].slice(0, 6)
  })
  let adding = $state(false)
  let problem = $state('')
  const unknown = $derived(problem.startsWith('There is no account'))
  /** Who got no further than that, for the invite. */
  let invited = $state('')
  async function share(address: string, name = address) {
    if (adding) return false
    adding = true
    problem = ''
    const done = await request('POST', `/projects/${project.id}/members`, { email: address }, ({ message }) => (problem = message))
    adding = false
    if (done) toast(`Shared with ${name}`)
    return !!done
  }

  async function add(event: SubmitEvent) {
    event.preventDefault()
    const sent = email
    // Someone may be typing the next one already.
    if ((await share(sent)) && email === sent) email = ''
  }

  async function remove({ id, name }: { id: string; name: string }) {
    const from = project
    const yes = await askFirst({ title: `Remove ${name} from ${quoted(from.name)}?`, text: 'Their tasks stay in the project, without them.', button: `Remove ${name}`, danger: true })
    if (yes && store.members[from.id]?.some((member) => member.id === id)) removeMember(from, id)
  }

  async function passOn({ id, name }: { id: string; name: string }) {
    const from = project
    const yes = await askFirst({
      title: `Make ${name} the owner of ${quoted(from.name)}?`,
      text: `You stay in the project, but only ${name} can share, archive or delete it then, and make you the owner again. Guest links and invite links keep working.`,
      button: 'Make owner',
      danger: true,
    })
    if (yes && (await request('PUT', `/projects/${from.id}/owner`, { user_id: id }))) toast(`${name} is the owner now`)
  }
</script>

<Modal title="Share “{project.name}”" look={lookOf(project)} {onclose}>
  {#if owner}
    <div class="tabs" role="group" aria-label="Share with">
      <button type="button" aria-pressed={tab === 'people'} onclick={() => (tab = 'people')}><Icon name="users" size={17} />People</button>
      <button type="button" aria-pressed={tab === 'links'} onclick={() => { tab = 'links'; problem = '' }}><Icon name="link" size={17} />Guest links</button>
    </div>
  {/if}
  <div class="content">
    {#if owner && tab === 'links'}<GuestLinks {project} />{:else}
    {#if owner}
      <form class="row" onsubmit={add}>
        <input class="field" type="email" required data-autofocus placeholder="Email address of someone here" aria-label="Email address" aria-describedby={problem ? 'share-problem' : undefined} bind:value={email} oninput={() => (problem = '')} />
        <button class="btn primary" disabled={adding}>Add</button>
      </form>
      {#if problem}<p class="problem small" id="share-problem" role="alert">{problem}</p>{/if}
      {#if known.length}
        <div class="known" role="group" aria-label="People from your other projects">
          {#each known as member (member.id)}
            <button type="button" title={member.email} aria-label="Add {member.name}" disabled={adding} onclick={() => share(member.email, member.name)}><Avatar id={member.id} name={member.name} size={22} /><span class="truncate">{member.name}</span><Icon name="plus" size={15} /></button>
          {/each}
        </div>
      {/if}
      {#if !inviting}
        <button type="button" class="link row" onclick={() => { invited = unknown ? email : ''; inviting = true; problem = '' }}><Icon name="link" size={16} />Create an invite link</button>
      {:else}
        <p class="small muted">
          {store.user?.is_admin ? 'Whoever opens the link can create an account if they have none.' : 'The link is only for people who already have an account.'}
        </p>
      {/if}
      <Invites path="/projects/{project.id}/invites" bind:adding={inviting} used={members.length} to={invited} />
    {/if}
    {#if members.length > MANY}<input class="field" type="search" placeholder="Find someone among {members.length} people" aria-label="Find someone" bind:value={query} />{/if}
    <ul>
      {#each found.shown as member (member.id)}
        <li class="row">
          <Avatar id={member.id} name={member.name} size={30} />
          <span class="grow truncate">{member.name}<br /><span class="small muted">{member.email}</span></span>
          {#if member.id === project.owner_id}
            <span class="small muted">Owner</span>
          {:else if owner}
            <Popover label="Actions for {member.name}">
              {#snippet button()}<Icon name="more" />{/snippet}
              {#snippet children(close)}
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <div class="menu" onclick={close}>
                  {#if !member.disabled}<button type="button" onclick={() => passOn(member)}><Icon name="user" size={16} />Make owner…</button>{/if}
                  <button type="button" class="danger" onclick={() => remove(member)}><Icon name="close" size={16} />Remove from project…</button>
                </div>
              {/snippet}
            </Popover>
          {/if}
        </li>
      {/each}
    </ul>
    {#if found.more}<p class="small muted">{found.more} more, type to find them</p>{/if}
    {#if !owner}<p class="small muted">Only {membersOf(project.id).find(({ id }) => id === project.owner_id)?.name ?? 'the owner'} can add people and create guest links, as the owner of this project.</p>{/if}
    {/if}
  </div>
</Modal>

<style>
  .tabs { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; margin: 8px 18px 4px; padding: 3px; border-radius: 10px; background: var(--bg-hover); }
  .tabs button { display: flex; align-items: center; justify-content: center; gap: 8px; padding: 7px; border-radius: 8px; font-weight: 600; font-size: 14px; color: var(--muted); }
  .tabs button:hover { color: var(--text); }
  .tabs [aria-pressed='true'] { background: var(--bg-chosen); color: var(--text); box-shadow: 0 1px 3px rgb(0 0 0 / 0.14); }
  .content { display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; padding: 10px 18px 18px; }
  .known { display: flex; flex-wrap: wrap; gap: 7px; }
  .known button { display: flex; align-items: center; gap: 7px; max-width: 100%; padding: 4px 10px 4px 5px; border: 1px solid var(--line); border-radius: 99px; font-size: 14px; }
  .known button:hover { background: var(--bg-hover); }
  .known button > :global(svg) { color: var(--muted); }
  li { padding: 6px 0; line-height: 1.3; }
  .problem { margin-top: -4px; color: var(--danger); }
</style>
