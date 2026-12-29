/** The pages of the settings, with other words to find them by. */
export const TABS: { path: string; title: string; words: string }[] = [
  { path: '/settings', title: 'General', words: 'appearance theme dark light colors font text size planning start page daily goal reminders notifications ntfy push week time format' },
  { path: '/settings/account', title: 'Account', words: 'name email password single sign-on sso sessions devices sign out' },
  { path: '/settings/labels', title: 'Labels', words: 'tags colors' },
  { path: '/settings/templates', title: 'Templates', words: '' },
  { path: '/settings/data', title: 'Your data', words: 'import export backup calendar feed wall display' },
  { path: '/settings/api', title: 'API', words: 'keys tokens webhooks' },
  { path: '/settings/about', title: 'About', words: 'version github source code help documentation report problem' },
]

export const ADMIN_TABS: typeof TABS = [
  { path: '/admin', title: 'Overview', words: 'admin server statistics activity version' },
  { path: '/admin/people', title: 'People and invites', words: 'admin users accounts members sign up' },
  { path: '/admin/settings', title: 'Server settings', words: 'admin limits announcement name sign-in text open sign-up default theme' },
  { path: '/admin/maintenance', title: 'Maintenance', words: 'admin backup jobs clean up database close upgrade' },
  { path: '/admin/log', title: 'Audit log', words: 'admin history security signed in failed' },
]

/** Scrolls to the current page where the tabs don't fit. Attach it to their links. */
export const showTab = (isCurrent: boolean) => (link: HTMLElement) => {
  const bar = link.parentElement!
  if (isCurrent) bar.scrollLeft = link.offsetLeft - bar.offsetLeft - (bar.clientWidth - link.offsetWidth) / 2
}
