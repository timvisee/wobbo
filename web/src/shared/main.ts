import { mount } from 'svelte'
import '../app.css'
import { applyTheme } from '../lib/theme.svelte'
import Shared from './Shared.svelte'

applyTheme()
mount(Shared, { target: document.getElementById('app')! })
