<script lang="ts">
  import { untrack } from 'svelte'
  import { go } from '../lib/router.svelte'
  import { addProject, updateProject } from '../lib/actions'
  import { templateDialog } from '../lib/template-actions.svelte'
  import { COLORS } from '../lib/theme.svelte'
  import type { Project } from '../lib/types'
  import ColorPicker from './ColorPicker.svelte'
  import Modal from './Modal.svelte'

  let { project, onclose }: { project?: Project; onclose: () => void } = $props()

  let input = $state(
    untrack(() => ({
      name: project?.name ?? '',
      color: project?.color ?? Object.keys(COLORS)[1 + Math.floor(Math.random() * 9)],
      layout: project?.layout ?? 'list',
    })),
  )

  function submit(event: SubmitEvent) {
    event.preventDefault()
    input.name = input.name.trim()
    if (!input.name) return
    if (project) updateProject(project, { ...input })
    const id = project?.id ?? addProject({ ...input })
    onclose()
    go(`/project/${id}`)
  }
</script>

<Modal title={project ? 'Edit project' : 'New project'} {onclose} width={400}>
  <form onsubmit={submit}>
    <label class="stack">Name<input class="field" data-autofocus required maxlength="120" bind:value={input.name} /></label>
    <ColorPicker bind:value={input.color} />
    <fieldset>
      <legend>Layout</legend>
      <label class="row"><input type="radio" name="layout" value="list" bind:group={input.layout} />List</label>
      <label class="row"><input type="radio" name="layout" value="board" bind:group={input.layout} />Board</label>
    </fieldset>
    <button class="btn primary">{project ? 'Save' : 'Create project'}</button>
    {#if !project}<button type="button" class="link small from" onclick={() => { onclose(); templateDialog.open = { use: true } }}>Use a template…</button>{/if}
  </form>
</Modal>

<style>
  form { display: grid; gap: 16px; padding: 10px 18px 18px; }
  fieldset { border: 0; padding: 0; margin: 0; display: flex; flex-wrap: wrap; gap: 8px 14px; }
  .from { justify-self: center; }
  legend { font-weight: 600; font-size: 14px; padding-bottom: 6px; }
</style>
