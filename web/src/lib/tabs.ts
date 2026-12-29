/** The pages of the settings, with other words to find them by. */
export const TABS: { path: string; title: string; words: string }[] = [
  { path: '/settings', title: 'General', words: 'appearance theme dark light colors font text size planning start page daily goal reminders notifications week time format' },
  { path: '/settings/account', title: 'Account', words: 'name email password single sign-on sso sessions devices sign out' },
  { path: '/settings/labels', title: 'Labels', words: 'tags colors' },
  { path: '/settings/templates', title: 'Templates', words: '' },
  { path: '/settings/data', title: 'Your data', words: 'import export backup calendar feed wall display' },
  { path: '/settings/api', title: 'API', words: 'keys tokens webhooks' },
]
