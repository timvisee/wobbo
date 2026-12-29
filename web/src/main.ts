import { mount } from 'svelte'
import App from './App.svelte'
import './app.css'
import './fonts.css'
import { applyTheme } from './lib/theme.svelte'

applyTheme()
mount(App, { target: document.getElementById('app')! })

// Not while developing, where it would get in the way of hot reloading. Browsers
// only support this on HTTPS and localhost.
if (import.meta.env.PROD) navigator.serviceWorker?.register('/sw.js').catch(console.error)

// Without it, get the other parts of the app later on. They may be gone once the
// server was upgraded.
setTimeout(() => {
  if (navigator.serviceWorker?.controller) return
  for (const link of document.querySelectorAll<HTMLLinkElement>('link[rel=part]')) link.rel = 'prefetch'
}, 10_000)
