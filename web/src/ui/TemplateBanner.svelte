<script lang="ts">
  // Shown on a project that is only there to change a template.
  import { deleteProject } from '../lib/actions'
  import { askFirst, quoted } from '../lib/question.svelte'
  import { go } from '../lib/router.svelte'
  import { sectionsOf, store } from '../lib/store.svelte'
  import { findTemplate, forgetOrigin, originOf, saveTemplate, templateDialog } from '../lib/template-actions.svelte'
  import { hasDates, longDate, snapshot } from '../lib/templates'
  import type { Project } from '../lib/types'
  import Icon from './Icon.svelte'

  let { project }: { project: Project } = $props()
  const origin = $derived(originOf(project.id))
  const template = $derived(origin?.editing ? findTemplate(origin.template) : undefined)

  function done() {
    // The project is no longer passed in once it is deleted.
    const { id } = project
    deleteProject(project)
    forgetOrigin(id)
    go('/settings/templates', true)
  }
  /** Returns the template. */
  function save() {
    const { name, data } = template!
    const { id, color, layout, look } = project
    const tasks = store.tasks.filter((task) => task.project_id === id && !task.completed_at)
    const { day, given } = origin!
    const templateId = template!.id
    const next = snapshot({ kind: data.kind, color, layout, look, sections: sectionsOf(id), tasks }, day, given)
    done()
    if (JSON.stringify(next) !== JSON.stringify($state.snapshot(data))) saveTemplate(name, next, templateId)
    return findTemplate(templateId)!
  }
  function use() {
    templateDialog.open = { use: true, template: save() }
  }
  async function cancel() {
    const { id } = project
    const yes = await askFirst({ title: `Stop editing ${quoted(template!.name)}?`, text: 'Your changes to the template will be lost.', button: 'Stop editing', danger: true })
    if (yes && project?.id === id) done()
  }
</script>

{#if template && origin}
  <div class="banner" role="status">
    <p>
      <strong>You’re editing the template “{template.name}”.</strong>
      Change this project as you like, then save it. {#if hasDates(template.data)}Dates count from {longDate(origin.day)}.{/if}
    </p>
    <div class="row">
      <button type="button" class="btn primary use" title="Saves what you changed first" onclick={use}><Icon name="template" size={16} />Use template</button>
      <button type="button" class="btn" onclick={save}>Save template</button>
      <button type="button" class="btn" onclick={cancel}>Cancel</button>
    </div>
  </div>
{/if}

<style>
  .banner { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; padding: 12px 14px; margin-bottom: 18px; border-radius: 10px; background: var(--accent-soft); }
  p { flex: 1 1 300px; }
  strong { display: block; }
  .use { display: flex; align-items: center; gap: 7px; }
</style>
