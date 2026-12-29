<script lang="ts">
  import { ApiError, api, isUnreachable } from '../lib/api'
  import { go } from '../lib/router.svelte'
  import { request } from '../lib/sync.svelte'
  import Empty from '../ui/Empty.svelte'
  import Loading from '../ui/Loading.svelte'

  let { token }: { token: string } = $props()

  let invite = $state<{ inviter: string; project: string | null }>()
  let error = $state<ApiError>()
  let busy = $state(false)
  function load() {
    error = undefined
    api<typeof invite>('GET', `/invites/${token}`).then((result) => (invite = result)).catch((failure) => (error = failure))
  }
  $effect(load)

  async function join() {
    busy = true
    const joined = await request<{ project_id: string }>('POST', `/invites/${token}/accept`)
    if (joined) go(`/project/${joined.project_id}`, true)
    busy = false
  }
</script>

<div class="page">
  <header><h1>Invite</h1></header>
  {#if error}
    {#if isUnreachable(error)}
      <Empty icon="offline" title={error.message} text="You need a connection to open an invite." />
      <button type="button" class="btn" onclick={load}>Try again</button>
    {:else}
      <Empty mood="puzzled" title={error.message} text="Did you use it yourself? Then you’re in, and find what is shared with you in the list of projects. Otherwise, ask whoever sent it for a new one." />
      <a class="btn" href="/">Go to your tasks</a>
    {/if}
  {:else if invite?.project}
    <Empty mood="hello" title="{invite.inviter} invited you to {invite.project}" text="Everyone in a project sees its tasks, and can add and change them." />
    <button type="button" class="btn primary" disabled={busy} onclick={join}>Join project</button>
  {:else if invite}
    <Empty icon="user" title="You already have an account" text="This invite is for creating one. Pass it on to someone else, it still works." />
    <a class="btn" href="/">Go to your tasks</a>
  {:else}<Loading />
  {/if}
</div>

<style>
  .btn { display: block; width: fit-content; margin: -44px auto 0; }
</style>
