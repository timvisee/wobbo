<script lang="ts">
  import { backText } from '../../lib/back'
  import { ask, type Options, type ShownOptions } from '../../lib/admin'
  import { store } from '../../lib/store.svelte'
  import { toast } from '../../lib/toasts.svelte'
  import AccentPicker from '../AccentPicker.svelte'
  import Icon from '../Icon.svelte'
  import Loading from '../Loading.svelte'

  type Key = keyof Options
  let shown = $state.raw<ShownOptions>()
  let failed = $state(false)
  const load = () => ask<ShownOptions>('GET', '/admin/options').then((result) => { shown = result; failed = !result })
  void load()

  /** Long texts that couldn't be saved, which nobody wants to type again. */
  let unsaved = $state<Partial<Record<Key, string>>>({})

  /** Null goes back to the default. */
  async function save(key: Key, value: unknown, input?: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement) {
    const result = await ask<ShownOptions>('PATCH', '/admin/options', { [key]: value })
    if (result) {
      shown = result
      delete unsaved[key]
      toast('Saved')
    } else if (input && shown) {
      // What is on screen is what counts.
      if (input.type === 'checkbox') (input as HTMLInputElement).checked = !!shown.options[key]
      else if (input.type === 'textarea') unsaved[key] = input.value
      else input.value = `${shown.options[key]}`
    }
  }
  const defaultText = (value: unknown) => (value === true ? 'on' : value === false ? 'off' : value === '' ? 'empty' : `${value}`)
</script>

{#snippet about(key: Key, title: string, text: string)}
  <span class="about">
    <strong id="option-{key}">{title}</strong>
    <span class="muted small">{text}
      {#if unsaved[key] !== undefined}
        <span class="error">This isn’t saved yet.</span>
        <button type="button" class="link" aria-label="Save {title} again" onclick={(event) => { event.preventDefault(); void save(key, unsaved[key]) }}>Try again</button>
      {/if}
      {#if shown!.changed.includes(key)}
        <button type="button" class="link" aria-label="Reset to {defaultText(shown!.defaults[key])}: {title}" onclick={(event) => { event.preventDefault(); void save(key, null) }}>Reset to {defaultText(shown!.defaults[key])}</button>
      {/if}</span>
  </span>
{/snippet}
{#snippet toggle(key: Key, title: string, text: string)}
  <label class="setting" for="set-{key}">{@render about(key, title, text)}<input id="set-{key}" type="checkbox" checked={shown!.options[key] as boolean} onchange={(event) => save(key, event.currentTarget.checked, event.currentTarget)} /></label>
{/snippet}
{#snippet number(key: Key, title: string, text: string, min: number, max: number)}
  <label class="setting" for="set-{key}">{@render about(key, title, text)}<input id="set-{key}" class="field" type="number" {min} {max} required value={shown!.options[key]} onchange={(event) => event.currentTarget.reportValidity() && save(key, event.currentTarget.valueAsNumber, event.currentTarget)} /></label>
{/snippet}
{#snippet choice(key: Key, title: string, text: string, choices: Record<string, string>)}
  <label class="setting" for="set-{key}">{@render about(key, title, text)}
    <select id="set-{key}" class="field" value={shown!.options[key]} onchange={(event) => save(key, event.currentTarget.value, event.currentTarget)}>
      {#each Object.entries(choices) as [value, name] (value)}<option {value}>{name}</option>{/each}
    </select>
  </label>
{/snippet}

{#if shown}
  <p class="muted small intro">Changes are saved right away, and apply to everyone.</p>
  <section>
    <h2><Icon name="edit" />General</h2>
    <label class="setting" for="set-name">{@render about('name', 'Name', 'Shown on the sign-in page and in the title of the window.')}
      <input id="set-name" class="field" maxlength="60" required value={shown.options.name} onchange={(event) => event.currentTarget.reportValidity() && save('name', event.currentTarget.value, event.currentTarget)} /></label>
    <label class="setting tall" for="set-announcement">{@render about('announcement', 'Announcement', 'Shown at the top to everyone who is signed in, until they dismiss it. Leave it empty for none.')}
      <textarea id="set-announcement" class="field" rows="2" maxlength="500" value={unsaved.announcement ?? shown.options.announcement} onchange={(event) => save('announcement', event.currentTarget.value, event.currentTarget)}></textarea></label>
    <label class="setting tall" for="set-sign_in_text">{@render about('sign_in_text', 'Text on the sign-in page', 'For example whose server this is, or who to ask for an account. Everyone who visits can read it. Links work.')}
      <textarea id="set-sign_in_text" class="field" rows="3" maxlength="1000" value={unsaved.sign_in_text ?? shown.options.sign_in_text} onchange={(event) => save('sign_in_text', event.currentTarget.value, event.currentTarget)}></textarea></label>
    <label class="setting" for="set-back_url">{@render about('back_url', 'Back link on the sign-in page', 'For a way back to your website, intranet or account page. Leave it empty for none.')}
      <input id="set-back_url" class="field" type="url" maxlength="1000" placeholder="https://example.com" value={shown.options.back_url} onchange={(event) => event.currentTarget.reportValidity() && save('back_url', event.currentTarget.value, event.currentTarget)} /></label>
    {#if shown.options.back_url}
      <label class="setting" for="set-back_text">{@render about('back_text', 'Text of the back link', '')}
        <input id="set-back_text" class="field" maxlength="40" placeholder={backText({ back_url: shown.options.back_url })} value={shown.options.back_text} onchange={(event) => save('back_text', event.currentTarget.value, event.currentTarget)} /></label>
    {/if}
  </section>
  <section>
    <h2><Icon name="lock" />Access</h2>
    {@render toggle('open_signup', 'Open sign-up', 'Let anyone create an account. Otherwise people need an invite.')}
    {@render toggle('verify_email', 'Confirm email addresses', `With a link in an email, for a new account and when people change their address. Accounts that exist already stay as they are.${store.server.mail ? '' : ' This does nothing until the configuration has a mail server.'}`)}
    {@render toggle('guest_links', 'Guest links', 'Let people share a project with a link that works without an account. Turning this off stops all existing links.')}
    {@render toggle('account_sync', 'Sync with other apps', 'Let people keep their projects in sync with an account at another app. Turning this off pauses it for everyone who uses it, and tells them.')}
    {@render choice('webhooks', 'Webhooks', 'Who can send changes to addresses on the network of this server. Public addresses are fine for everyone.', { off: 'Nobody, turn them off', public: 'Nobody, only public addresses', admins: 'Administrators', everyone: 'Everyone' })}
    {@render number('session_days', 'Days to stay signed in', 'After that they have to sign in again. Lowering it also limits devices that are signed in already.', 1, 3650)}
  </section>
  <section>
    <h2><Icon name="shield" />Guessing and flooding</h2>
    {@render number('max_wrong', 'Wrong passwords', 'For one account from one address. After that they have to wait. An address gets 5 times this for all accounts together, and an account 10 times this from everywhere.', 3, 100)}
    {@render number('wait_minutes', 'Minutes to wait', 'After too many wrong passwords or codes. People who are signed in already don’t notice.', 1, 1440)}
    {@render number('max_requests', 'Requests per minute', 'From one address, to stop floods. People on the same network can share an address. Use 0 for no limit, or at least 100.', 0, 1_000_000)}
  </section>
  <section>
    <h2><Icon name="bell" />Problems</h2>
    {#if !store.server.mail}<p class="muted small">Without a mail server in the configuration, administrators only see problems in the app and on their devices.</p>{/if}
    {@render toggle('problem_emails', 'Email about problems', 'When a backup fails, the disk is almost full or something else on the server needs attention, and when it’s solved.')}
    <label class="setting" for="set-problem_address">{@render about('problem_address', 'Send these to', 'Leave it empty to send them to all administrators.')}
      <input id="set-problem_address" class="field" type="email" maxlength="200" placeholder="All administrators" value={shown.options.problem_address} onchange={(event) => event.currentTarget.reportValidity() && save('problem_address', event.currentTarget.value, event.currentTarget)} /></label>
  </section>
  <section>
    <h2><Icon name="palette" />Appearance</h2>
    <p class="muted small">For people who didn’t choose these themselves, and the sign-in page.</p>
    {@render choice('theme', 'Theme', 'Automatic follows the device.', { system: 'Automatic', light: 'Light', dark: 'Dark' })}
    <div class="setting">{@render about('accent', 'Color', '')}
      <AccentPicker labelledby="option-accent" value={shown.options.accent} onchange={(accent) => save('accent', accent)} /></div>
  </section>
  <section>
    <h2><Icon name="goal" />Limits</h2>
    <p class="muted small">Use 0 for no limit. What exists already stays when you lower one.</p>
    {@render number('max_projects', 'Projects per person', 'That they own. Projects of others don’t count.', 0, 1_000_000)}
    {@render number('max_tasks', 'Open tasks per project', '', 0, 1_000_000)}
    {@render number('max_guest_links', 'Guest links per project', '', 0, 1_000_000)}
    {@render number('max_keys', 'API keys per person', '', 0, 1_000_000)}
    {@render number('max_webhooks', 'Webhooks per person', '', 0, 1_000_000)}
  </section>
  <section>
    <h2><Icon name="archive" />History</h2>
    {@render number('keep_deleted_days', 'Days in the trash', 'After this, deleted tasks are gone for good.', 1, 3650)}
    {@render number('keep_activity_days', 'Days of activity', 'How long to keep what happened to tasks.', 7, 3650)}
    {@render number('keep_log_days', 'Days in the log', 'How long to keep who signed in, shared and changed what.', 7, 3650)}
  </section>
{:else}<Loading {failed} retry={load} />{/if}

<style>
  .error { color: var(--danger); }
  .intro { margin-bottom: 22px; }
  section { max-width: 720px; margin-bottom: 34px; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 17px; margin-bottom: 3px; }
  h2 :global(svg) { color: var(--accent); }
  .setting { display: flex; align-items: center; justify-content: space-between; gap: 10px 24px; min-height: 58px; padding: 9px 0; border-bottom: 1px solid var(--line-soft); }
  .about strong { display: block; font-weight: 500; }
  .field { width: 230px; flex: none; }
  textarea { resize: vertical; }
  [type='checkbox'] { width: 20px; height: 20px; flex: none; }
  [type='number'] { width: 110px; }
  @media (max-width: 760px) {
    .setting:has(select, textarea, :global([role='radiogroup']), input:not([type='checkbox'], [type='number'])) { flex-direction: column; align-items: stretch; }
    .setting :is(select, textarea, input:not([type='checkbox'], [type='number'])) { width: 100%; }
  }
</style>
