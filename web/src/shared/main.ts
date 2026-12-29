import { mount } from 'svelte'
import '../app.css'
import { applyTheme } from '../lib/theme.svelte'
import Shared from './Shared.svelte'

applyTheme()
mount(Shared, { target: document.getElementById('app')! })

// Only for this page, so that guests don't get the whole app. Needs HTTPS.
if (import.meta.env.PROD) navigator.serviceWorker?.register('/guest-sw.js', { scope: '/shared/' }).catch(console.error)
