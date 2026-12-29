import { mount } from 'svelte'
import '../app.css'
import Wall from './Wall.svelte'

mount(Wall, { target: document.getElementById('app')! })
