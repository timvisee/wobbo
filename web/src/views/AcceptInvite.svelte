<script lang="ts">
  import { api } from '../lib/api'
  import { go } from '../lib/router.svelte'
  import { request } from '../lib/sync.svelte'
  import Loading from '../ui/Loading.svelte'

  let { token }: { token: string } = $props()

  let invite = $state<{ inviter: string; project: string | null }>()
  let error = $state('')
  $effect(() => {
    api<typeof invite>('GET', `/invites/${token}`).then((result) => (invite = result)).catch((failure) => (error = failure.message))
  })

  async function join() {
    const joined = await request<{ project_id: string }>('POST', `/invites/${token}/accept`)
    if (joined) go(`/project/${joined.project_id}`, true)
  }
</script>

<div class="page">
  <header><h1>Invite</h1></header>
  {#if error}
    <p>{error}.</p>
  {:else if invite?.project}
    <p>{invite.inviter} invited you to <strong>{invite.project}</strong>.</p>
    <button type="button" class="btn primary" onclick={join}>Join project</button>
  {:else if invite}
    <p>This invite is for creating an account, but you already have one. Pass it on to someone else.</p>
  {:else}<Loading />
  {/if}
</div>

<style>
  .btn { margin-top: 14px; }
</style>
