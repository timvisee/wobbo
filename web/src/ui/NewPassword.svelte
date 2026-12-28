<script lang="ts">
  // Choosing a password, with help to make it a good one.
  import { MIN_LENGTH, passwordProblem } from '../lib/password'
  import Icon from './Icon.svelte'

  interface Props {
    label: string
    value: string
    /** Name and email address, which make for a bad password. */
    personal?: string[]
  }
  let { label, value = $bindable(), personal = [] }: Props = $props()

  const id = $props.id()
  let input: HTMLInputElement
  let visible = $state(false)
  /** Only complain once the user is done typing. */
  let complain = $state(false)

  const problem = $derived(passwordProblem(value, personal))
  const length = $derived([...value].length)
  const strength = $derived(problem ? 1 : length < 12 ? 2 : 3)
  const verdict = $derived(!problem ? 'good' : complain ? 'bad' : '')
  const message = $derived.by(() => {
    if (!value) return complain ? `Choose a password of at least ${MIN_LENGTH} characters` : `At least ${MIN_LENGTH} characters. A few random words work well.`
    const missing = MIN_LENGTH - length
    switch (problem) {
      case 'short': return `Too short, add at least ${missing} more ${missing === 1 ? 'character' : 'characters'}`
      case 'long': return 'Too long, use at most 256 characters'
      case 'common': return 'Too easy to guess. Try a few random words, like “lamp tulip orbit”.'
      case 'personal': return 'Too close to your name or email address. Try a few random words instead.'
      default: return strength === 3 ? 'Strong password' : 'Good enough, longer is even better'
    }
  })

  /** Start over, after saving. */
  export function reset() {
    value = ''
    complain = visible = false
  }

  /** Whether the password will do. Points out the problem if not. */
  export function check(): boolean {
    if (!problem) return true
    complain = true
    input.focus()
    return false
  }
</script>

<div class={['new-password', verdict]}>
  <label class="stack" for={id}>{label}</label>
  <div class="input">
    <input {id} class="field" type={visible ? 'text' : 'password'} autocomplete="new-password" autocapitalize="off" spellcheck="false"
      aria-describedby="{id}-hint" aria-invalid={verdict === 'bad'} bind:this={input} bind:value onblur={() => { if (value) complain = true }} />
    <button type="button" aria-label="{visible ? 'Hide' : 'Show'} what you typed" onclick={() => (visible = !visible)}>{visible ? 'Hide' : 'Show'}</button>
  </div>
  {#if value}
    <div class="meter" aria-hidden="true">{#each [1, 2, 3] as step (step)}<i class={{ on: step <= strength }}></i>{/each}</div>
  {/if}
  <p id="{id}-hint" aria-live="polite">
    {#if verdict}<Icon name={verdict === 'good' ? 'check' : 'close'} size={15} />{/if}<span>{message}</span>
  </p>
</div>

<style>
  .new-password { display: grid; gap: 5px; width: 100%; }
  .input { position: relative; }
  .field { padding-right: 62px; }
  .input button { position: absolute; inset: 1px 1px 1px auto; padding: 0 12px; border-radius: 7px; color: var(--muted); font-size: 13px; font-weight: 600; }
  .input button:hover { color: var(--text); }
  .meter { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; margin-top: 3px; }
  .meter i { height: 4px; border-radius: 2px; background: var(--line); transition: background 0.2s; }
  .meter .on { background: var(--soon); }
  .good .on { background: var(--accent); }
  .bad .on { background: var(--danger); }
  p { display: flex; gap: 5px; font-size: 13px; line-height: 1.4; color: var(--muted); }
  p :global(svg) { margin-top: 1.5px; }
  .good p { color: var(--accent); }
  .bad p { color: var(--danger); }
  .bad .field { border-color: var(--danger); }
  .bad .field:focus { outline-color: var(--danger); }
</style>
