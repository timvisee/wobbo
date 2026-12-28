<script lang="ts">
  import { removeMember } from '../lib/actions'
  import { membersOf, store } from '../lib/store.svelte'
  import { request } from '../lib/sync.svelte'
  import { toast } from '../lib/toasts.svelte'
  import type { Project } from '../lib/types'
  import Avatar from './Avatar.svelte'
  import CopyLink from './CopyLink.svelte'
  import Icon from './Icon.svelte'
  import Modal from './Modal.svelte'

  let { project, onclose }: { project: Project; onclose: () => void } = $props()

  let email = $state('')
  let link = $state('')
  const owner = $derived(project.owner_id === store.user?.id)

  async function add(event: SubmitEvent) {
    event.preventDefault()
    if (await request('POST', `/projects/${project.id}/members`, { email })) {
      toast(`Shared with ${email}`)
      email = ''
    }
  }
  async function invite() {
    const result = await request<{ token: string }>('POST', `/projects/${project.id}/invites`)
    if (result) link = `${location.origin}/invite/${result.token}`
  }
</script>

<Modal title="Share “{project.name}”" {onclose}>
  <div class="content">
    {#if owner}
      <form class="row" onsubmit={add}>
        <input class="field" type="email" required data-autofocus placeholder="Email address of someone here" aria-label="Email address" bind:value={email} />
        <button class="btn primary">Add</button>
      </form>
      {#if link}
        <CopyLink {link} />
        <p class="small muted">
          Works once, for 7 days. {store.user?.is_admin
            ? 'Whoever opens it can create an account if they have none.'
            : 'Only for people who already have an account.'}
        </p>
      {:else}
        <button type="button" class="link row" onclick={invite}><Icon name="link" size={16} />Create an invite link</button>
      {/if}
    {/if}
    <ul>
      {#each membersOf(project.id) as member (member.id)}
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
  </div>
</Modal>

<style>
  .content { display: grid; gap: 12px; padding: 10px 18px 18px; }
  li { padding: 6px 0; line-height: 1.3; }
</style>
