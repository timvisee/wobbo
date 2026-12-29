// Shows the theme and colors of the last visit right away, before the app itself
// has loaded. Browsers keep the first version of this file for offline use, so
// what to apply is all decided by the app, in lib/appearance.svelte.ts.
try {
  const root = document.documentElement
  const theme = localStorage.getItem('theme') ?? 'system'
  root.dataset.theme = theme
  const dark = theme === 'system' ? matchMedia('(prefers-color-scheme: dark)').matches : theme === 'dark'
  const { style, data } = JSON.parse(localStorage.getItem('look'))[dark ? 'dark' : 'light']
  for (const [name, value] of Object.entries(style)) root.style.setProperty(name, value)
  Object.assign(root.dataset, data)
} catch {
  // Nothing was stored yet.
}
