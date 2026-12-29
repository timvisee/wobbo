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
