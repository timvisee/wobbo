<script lang="ts">
  // Everything about a task that a guest can change. Uses the fields of the
  // browser, which work well on phones and keep this page small.
  import { fitting, linkTo, toTyped } from '../lib/references'
  import { onDestroy, untrack } from 'svelte'
  import { describeRule } from '../lib/dates'
  import { PRIORITY_NAMES } from '../lib/theme.svelte'
  import { askFirst } from '../lib/question.svelte'
  import Modal from '../ui/Modal.svelte'
  import type { Details, Draft, GuestTask, View } from './changes'

  interface Props {
    task: GuestTask
    sections: View['sections']
    look: View['look']
    today: string
    onsave: (input: Details) => void
    onclose: () => void
    /** Whether something was changed that isn't saved. */
    changed?: boolean
    /** What that is, for when this goes away for another reason than closing it. */
    draft?: Draft
  }
  let { task, sections, look, onsave, onclose, changed = $bindable(false), draft = $bindable() }: Props = $props()

  // As it was when opened. Only what is different gets sent, so that others can
  // change something else in the meantime.
  const named = untrack(() => toTyped(task.content, () => undefined))
  /** Puts the links to other tasks back, as far as those are still in there. */
  const withLinks = (text: string) => named.refs.reduce((text, ref) => text.replace(`&${ref.name}`, () => linkTo(ref)), text)
  const before = untrack(() => ({
    content: named.text, description: task.description, due_date: task.due_date ?? '', due_time: task.due_time ?? '', priority: task.priority, section_id: task.section_id ?? '',
  }))
  let after = $state(untrack(() => ({ ...before, ...(draft?.id === task.id && draft.input) })))
  $effect(() => {
    changed = JSON.stringify(after) !== JSON.stringify(before)
    // Only what is different, as the rest can change in the meantime.
    draft = changed ? { id: task.id, input: Object.fromEntries(Object.entries(after).filter(([name, value]) => before[name as keyof typeof before] !== value)) } : undefined
  })
  onDestroy(() => (changed = false))
  async function leave({ target }: Event) {
    if (!changed || (await askFirst({ title: 'Leave without saving?', text: 'What you changed is lost then.', button: 'Leave', danger: true }))) onclose()
    else (target as HTMLDialogElement).showModal()
  }

  function save(event: SubmitEvent) {
    event.preventDefault()
    const { due_date, due_time } = after
    const input: Details = {}
    if (after.content.trim() !== before.content) input.content = fitting(withLinks(after.content.trim()))
    if (after.description.trim() !== before.description) input.description = after.description.trim()
    if (due_date !== before.due_date) input.due_date = due_date || null
    if (due_time !== before.due_time) input.due_time = due_time || null
    if (after.priority !== before.priority) input.priority = after.priority
    if (after.section_id !== before.section_id) input.section_id = after.section_id || null
    if (Object.keys(input).length) onsave(input)
    onclose()
  }
</script>

<Modal title="Change task" {look} onclose={leave}>
  <form onsubmit={save}>
    <label class="stack">Name<input class="field" required maxlength="2000" bind:value={after.content} /></label>
    <label class="stack">Note<textarea class="field" rows="3" maxlength="5000" bind:value={after.description}></textarea></label>
    <div class="pair">
      <label class="stack">Date<input class="field" type="date" bind:value={after.due_date} /></label>
      <label class="stack">Time<input class="field" type="time" disabled={!after.due_date} bind:value={after.due_time} /></label>
      <label class="stack">Priority
        <select class="field" bind:value={after.priority}>{#each [1, 2, 3, 4] as priority (priority)}<option value={priority}>{PRIORITY_NAMES[priority]}</option>{/each}</select>
      </label>
      {#if sections.length && !task.parent_id}
        <label class="stack">Section
          <select class="field" bind:value={after.section_id}><option value="">None</option>{#each sections as { id, name } (id)}<option value={id}>{name}</option>{/each}</select>
        </label>
      {/if}
    </div>
    {#if task.recurrence}<p class="muted small">Repeats {describeRule(task.recurrence)}</p>{/if}
    <div class="row"><button class="btn primary">Save</button><button type="button" class="btn" onclick={onclose}>Cancel</button></div>
  </form>
</Modal>

<style>
  form { display: grid; gap: 14px; padding: 10px 18px 18px; }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
  .pair .field { height: 42px; min-width: 0; }
  textarea { resize: vertical; }
</style>
