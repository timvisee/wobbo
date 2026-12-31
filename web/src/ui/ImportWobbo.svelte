<script lang="ts">
  // Gets everything from another Wobbo, with a key that is only used once.
  import { newId } from '../lib/actions'
  import { ApiError, api } from '../lib/api'
  import { readImport, type Import } from '../lib/import'
  import { ImportError } from '../lib/importing'
  import { store } from '../lib/store.svelte'
  import Loading from './Loading.svelte'
  import Modal from './Modal.svelte'
  import OtherWobbo, { host, type Checked } from './OtherWobbo.svelte'

  let { onfound, onclose }: { onfound: (found: Import) => Promise<void>; onclose: () => void } = $props()

  let address = $state('')
  let checked = $state.raw<Checked>()
  let token = $state('')
  let error = $state('')
  let progress = $state('')
  let busy = $state(false)
  let closed = false

  async function next(event: SubmitEvent) {
    event.preventDefault()
    error = ''
    busy = true
    try {
      if (checked) await load(checked.address)
      else {
        const result = await api<Checked>('POST', '/import/wobbo/check', { address: address.trim() })
        checked = result
        address = result.address
      }
    } catch (problem) {
      error = problem instanceof ImportError || problem instanceof ApiError ? problem.message : 'Something went wrong while reading your tasks'
    }
    busy = false
    progress = ''
  }
  async function load(from: string) {
    progress = `Retrieving your tasks from ${host(from)}…`
    const data = await api<unknown>('POST', '/import/wobbo', { address: from, token: token.trim() }, undefined, 180_000)
    if (closed) return
    progress = 'Looking for what is here already…'
    const found = await readImport('wobbo.json', new TextEncoder().encode(JSON.stringify(data)), store.today, newId)
    if (!closed) await onfound(found)
  }
  function close() {
    closed = true
    onclose()
  }
</script>

<Modal title="Import from another Wobbo" onclose={close}>
  <form onsubmit={next}>
    <p class="muted">Get your projects from another server, with completed tasks, comments and labels. You choose the projects in the next step.</p>
    <OtherWobbo purpose="import" bind:address bind:checked bind:token bind:error {busy}>
      <p class="small muted">It’s only used now and isn’t saved here. <em>Read</em> is enough, and the key expires by itself after a day.</p>
    </OtherWobbo>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="row end">
      {#if progress}<div class="grow" role="status"><Loading small text={progress} /></div>{/if}
      <button type="button" class="btn" onclick={close}>Cancel</button>
      {#if checked}<button class="btn primary" disabled={busy || !token.trim()}>Continue</button>{/if}
    </div>
  </form>
</Modal>

<style>
  form { display: grid; gap: 14px; padding: 6px 18px 18px; }
  p { margin: 0; }
  .end { justify-content: flex-end; align-items: center; }
</style>
