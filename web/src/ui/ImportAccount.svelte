<script lang="ts">
  // Asks for a token and what to import. The only place that names the other app. The token is only kept while loading.
  import { newId } from '../lib/actions'
  import type { Import } from '../lib/import'
  import { TOKEN_PAGE, loadAccount, type Choices } from '../lib/import-account'
  import { ImportError } from '../lib/importing'
  import { store } from '../lib/store.svelte'
  import Modal from './Modal.svelte'
  import Loading from './Loading.svelte'

  let { onfound, onclose }: { onfound: (found: Import) => Promise<void>; onclose: () => void } = $props()

  const OPTIONS: { name: keyof Choices; label: string; about: string }[] = [
    { name: 'completed', label: 'Completed tasks', about: 'Can take a minute if there are many' },
    { name: 'archived', label: 'Archived projects', about: '' },
    { name: 'comments', label: 'Comments', about: '' },
    { name: 'labels', label: 'Labels', about: 'With their colors' },
  ]
  let choices = $state<Choices>({ completed: true, archived: false, comments: true, labels: true })
  let token = $state('')
  let progress = $state('')
  let count = $state<number>()
  let error = $state('')
  let loading = $state.raw<AbortController>()

  async function load(event: SubmitEvent) {
    event.preventDefault()
    error = ''
    const controller = (loading = new AbortController())
    try {
      const found = await loadAccount({ ...$state.snapshot(choices), token: token.trim(), signal: controller.signal, progress: (text, found) => { progress = text; count = found } }, { today: store.today, newId })
      token = ''
      progress = 'Looking for what is here already…'
      count = undefined
      if (!controller.signal.aborted) await onfound(found)
    } catch (problem) {
      if (!controller.signal.aborted) error = problem instanceof ImportError ? problem.message : 'Something went wrong while reading your tasks'
    }
    loading = undefined
    progress = ''
  }
  function close() {
    loading?.abort()
    onclose()
  }
</script>

<Modal title="Import from Todoist" onclose={close}>
  <form onsubmit={load}>
    <p class="muted">Get everything from your Todoist account. You choose the projects in the next step.</p>
    <ol>
      <li><a class="link" href={TOKEN_PAGE} target="_blank" rel="noopener noreferrer">Open the page with your API token</a>, sign in there and copy it.</li>
      <li>
        <label for="token">Paste it here:</label>
        <input id="token" class="field" type="password" required autocomplete="off" spellcheck="false" data-1p-ignore data-lpignore="true" bind:value={token} disabled={!!loading} />
      </li>
    </ol>
    <p class="small muted">Wobbo only reads with it, straight from this browser. The token isn’t saved or sent to this server. It gives full access to your account there, so don’t share it.</p>
    <fieldset disabled={!!loading}>
      <legend>What to import</legend>
      {#each OPTIONS as { name, label, about } (name)}
        <label class="option"><input type="checkbox" bind:checked={choices[name]} /><span class="grow">{label}</span><span class="small muted">{about}</span></label>
      {/each}
    </fieldset>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if loading}<div role="status"><Loading small text={progress} {count} /></div>{/if}
    <div class="row end">
      <button type="button" class="btn" onclick={close}>Cancel</button>
      <button class="btn primary" disabled={!!loading || !token.trim()}>Continue</button>
    </div>
  </form>
</Modal>

<style>
  form { display: grid; gap: 14px; padding: 6px 18px 18px; }
  p { margin: 0; }
  ol { display: grid; gap: 10px; margin: 0; padding-left: 20px; }
  .field { width: 100%; margin-top: 6px; }
  fieldset { border: 0; margin: 0; padding: 0; }
  legend { padding: 0; margin-bottom: 4px; font-weight: 500; }
  .option { display: flex; align-items: center; gap: 10px; min-height: 40px; }
  .end { justify-content: flex-end; align-items: center; }
</style>
