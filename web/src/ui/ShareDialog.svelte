<script lang="ts">
  import { removeMember } from '../lib/actions'
  import { MANY, findPeople } from '../lib/people'
  import { membersOf, store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import type { Project } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import GuestLinks from './GuestLinks.svelte'
  import Icon from './Icon.svelte'
  import Invites from './Invites.svelte'
  import Modal from './Modal.svelte'

  let { project, onclose }: { project: Project; onclose: () => void } = $props()

  let tab = $state<'people' | 'links'>('people')
  let email = $state('')
  let query = $state('')
  let inviting = $state(false)
  const members = $derived(membersOf(project.id))
  const found = $derived(findPeople(members, query))
  const owner = $derived(project.owner_id === store.user?.id)

  async function add(event: SubmitEvent) {
    event.preventDefault()
    if (await request('POST', `/projects/${project.id}/members`, { email })) {
      toast(`Shared with ${email}`)
      email = ''
    }
  }
</script>

<Modal title="Share “{project.name}”" {onclose}>
  {#if owner}
    <div class="tabs" role="group" aria-label="Share with">
      <button type="button" aria-pressed={tab === 'people'} onclick={() => (tab = 'people')}><Icon name="users" size={17} />People</button>
      <button type="button" aria-pressed={tab === 'links'} onclick={() => (tab = 'links')}><Icon name="link" size={17} />Guest links</button>
    </div>
  {/if}
  <div class="content">
    {#if owner && tab === 'links'}<GuestLinks {project} />{:else}
    {#if owner}
      <form class="row" onsubmit={add}>
        <input class="field" type="email" required data-autofocus placeholder="Email address of someone here" aria-label="Email address" bind:value={email} />
        <button class="btn primary">Add</button>
      </form>
      {#if !inviting}
        <button type="button" class="link row" onclick={() => (inviting = true)}><Icon name="link" size={16} />Create an invite link</button>
      {:else}
        <p class="small muted">
          {store.user?.is_admin ? 'Whoever opens the link can create an account if they have none.' : 'The link is only for people who already have an account.'}
        </p>
      {/if}
      <Invites path="/projects/{project.id}/invites" bind:adding={inviting} />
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
            <button type="button" class="icon-btn" title="Remove" aria-label="Remove {member.name}"
              onclick={() => confirm(`Remove ${member.name} from this project?`) && removeMember(project, member.id)}>
              <Icon name="close" />
            </button>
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
  .tabs [aria-pressed='true'] { background: var(--bg-raised); color: var(--text); box-shadow: 0 1px 3px rgb(0 0 0 / 0.14); }
  .content { display: grid; gap: 12px; padding: 10px 18px 18px; }
  li { padding: 6px 0; line-height: 1.3; }
</style>
