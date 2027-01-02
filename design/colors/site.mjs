// Makes a copy of the start page of the website in every color, in light and dark.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { PALETTES, SHOWN, recolor } from './palettes.mjs'
const site = new URL('../../website/', import.meta.url), out = new URL('./out/', import.meta.url)
const read = (file) => readFileSync(new URL(file, site), 'utf8')
mkdirSync(new URL('shared/', out), { recursive: true })
for (const file of ['young-serif.woff2', 'figtree.woff2', 'demo.js']) cpSync(new URL(`assets/${file}`, site), new URL(`shared/${file}`, out))
const DARK = /@media \(prefers-color-scheme: dark\) \{ (.*?\}) \}/g
for (const id of SHOWN) {
  const p = PALETTES[id]
  const dir = new URL(`${id}/`, out)
  mkdirSync(dir, { recursive: true })
  for (const mood of ['calm', 'happy', 'hello', 'puzzled', 'sleepy']) writeFileSync(new URL(`wobbo-${mood}.svg`, dir), recolor(read(`assets/wobbo-${mood}.svg`), id))
  for (const dark of [false, true]) {
    const end = dark ? '-dark' : ''
    let css = read('style.css') + read('show.css')
    css = css.replaceAll('url(assets/', 'url(../shared/').replace('color-scheme: light dark', `color-scheme: ${dark ? 'dark' : 'light'}`).replace(DARK, dark ? '$1' : '')
      .replace('.teal .button { background: #ffc94d; color: #3a1420; }', `.teal .button { background: ${p.spark}; color: #3a1420; }`)
    const js = ['show.js', 'sky.js', 'play.js'].map((file) => `<script>${read(file)}</script>`).join('\n')
      .replaceAll("matchMedia('(prefers-color-scheme: dark)')", `({ matches: ${dark}, addEventListener() {} })`)
      .replace('new URLSearchParams(location.search)', `new URLSearchParams('${dark ? 'hour=22' : 'hour=11'}&season=summer')`)
    let html = read('index.html')
    html = html.replace(/<link rel="(canonical|icon|apple-touch-icon|preload|stylesheet)"[^>]*>\n?/g, '').replace(/<meta (name="(theme-color|twitter:card)"|property)[^>]*>\n?/g, '')
      .replace('</head>', () => `<meta name="robots" content="noindex">\n<style>${css}</style>\n</head>`)
      .replace(/<script src="(show|sky)\.js"><\/script>\n/g, '').replace('<script src="play.js"></script>', () => js)
      .replace(/<source media="\(prefers-color-scheme: dark\)"[^>]*>/g, '')
      .replace(/(?:assets|tour\/\w+)\/(phone-today|board|plan|wall|today)\.webp/g, (all, name) => `shots/${all.includes('tour/computer') ? 'today' : name === 'today' ? 'phone-today' : name}${end}.webp`)
      .replaceAll('shots/phone-today', 'shots/phone').replaceAll('assets/demo.js', '../shared/demo.js').replaceAll('assets/wobbo-', 'wobbo-')
      // Only this page is here.
      .replace('</body>', `<script>addEventListener('click', (event) => { const link = event.target.closest('a[href]'); if (link && !link.getAttribute('href').startsWith('#')) event.preventDefault() }, true)</script>\n</body>`)
    writeFileSync(new URL(dark ? 'dark.html' : 'index.html', dir), recolor(html, id))
  }
}
