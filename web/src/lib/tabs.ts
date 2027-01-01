import type { Feature } from './features'

/** The pages of the settings, with other words to find them by. */
export const TABS: { path: string; title: string; words: string; feature?: Feature }[] = [
  { path: '/settings', title: 'General', words: 'appearance theme dark light colors font text size planning start page daily goal reminders notifications ntfy push week time format keyboard shortcuts android app' },
  { path: '/settings/account', title: 'Account', words: 'name email password single sign-on sso sessions devices sign out delete account' },
  { path: '/settings/labels', title: 'Labels', words: 'tags colors' },
  { path: '/settings/templates', title: 'Templates', words: '', feature: 'templates' },
  { path: '/settings/data', title: 'Your data', words: 'import export backup calendar feed wall display' },
  { path: '/settings/api', title: 'API', words: 'keys tokens webhooks' },
  { path: '/settings/about', title: 'About', words: 'version github source code help documentation report problem' },
]

export const ADMIN_TABS: typeof TABS = [
  { path: '/admin', title: 'Overview', words: 'admin server statistics activity version health status disk https' },
  { path: '/admin/people', title: 'People', words: 'admin invites users accounts members sign up' },
  { path: '/admin/settings', title: 'Settings', words: 'admin server limits announcement name sign-in text open sign-up default theme' },
  { path: '/admin/maintenance', title: 'Maintenance', words: 'admin backup email jobs clean up database close upgrade' },
  { path: '/admin/log', title: 'Audit log', words: 'admin history security signed in failed' },
]

/** What people look for on those pages, by its heading there. */
export const SECTIONS: { path: string; heading: string; title: string; words: string }[] = [
  { path: '/settings', heading: 'Appearance', title: 'Theme and colors', words: 'appearance dark light mode font text size background look' },
  { path: '/settings', heading: 'Planning', title: 'Daily goal and planning', words: 'start page week' },
  { path: '/settings', heading: 'Reminders', title: 'Reminders and notifications', words: 'push ntfy email alert' },
  { path: '/settings', heading: 'Date and time', title: 'Date and time format', words: 'timezone 24 hour clock week start monday sunday' },
  { path: '/settings', heading: 'Features', title: 'Turn features on or off', words: 'enable disable hide simple templates plan my day chores turns roughly wait until waiting statistics goal' },
  { path: '/settings', heading: 'Keyboard', title: 'Turn shortcuts on or off', words: 'keyboard keys letters accessibility voice speech' },
  { path: '/settings/account', heading: 'Password', title: 'Change your password', words: 'security' },
  { path: '/settings/data', heading: 'Import', title: 'Import tasks from another app', words: 'csv ics move bring' },
  { path: '/settings/data', heading: 'Export', title: 'Export your tasks', words: 'backup download' },
  { path: '/settings/data', heading: 'Calendar', title: 'See your tasks in a calendar', words: 'feed ical ics subscribe' },
]

/** Scrolls to a part of the page that was just opened, once it is there. Not right away, as the page before
 * can have the same one, and a dialog may still have to close. */
export const showHeading = (text: string) => void setTimeout(() => find(text, 40), 50)
function find(text: string, tries: number) {
  const heading = [...document.querySelectorAll<HTMLElement>('main h2')].find((heading) => heading.textContent?.trim() === text)
  if (heading) {
    heading.scrollIntoView({ block: 'start' })
    // Continue from there with the keyboard.
    heading.tabIndex = -1
    heading.focus({ preventScroll: true })
  } else if (tries) setTimeout(() => find(text, tries - 1), 50)
}

/** Scrolls to the current page where the tabs don't fit. Attach it to their links. */
export const showTab = (isCurrent: boolean) => (link: HTMLElement) => {
  const bar = link.parentElement!
  if (isCurrent) bar.scrollLeft = link.offsetLeft - bar.offsetLeft - (bar.clientWidth - link.offsetWidth) / 2
}
