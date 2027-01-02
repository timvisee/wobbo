// Puts everything of out/ in a few files in out/page/, to publish as one page. Run it last.
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { SHOWN } from './palettes.mjs'
const out = new URL('./out/', import.meta.url), page = new URL('./page/', out)
rmSync(page, { recursive: true, force: true })
mkdirSync(page, { recursive: true })
for (const file of readdirSync(new URL('shared/', out))) cpSync(new URL(`shared/${file}`, out), new URL(file, page))
writeFileSync(new URL('index.html', page), readFileSync(new URL('index.html', out), 'utf8').replaceAll('shared/', ''))
const uri = (file) => `data:image/${file.pathname.endsWith('svg') ? 'svg+xml' : 'webp'};base64,${readFileSync(file).toString('base64')}`
const pictures = (id) => Object.fromEntries(readdirSync(new URL(`${id}/shots/`, out)).map((file) => [file.replace('.webp', ''), uri(new URL(`${id}/shots/${file}`, out))]))
const write = (id, pics) => writeFileSync(new URL(`${id}.js`, page), `(window.PICS ??= {}).${id} = ${JSON.stringify(pics, null, 1)}\n`)
write('mix', pictures('mix'))
for (const id of SHOWN) {
  const dir = new URL(`${id}/`, out), pics = pictures(id), own = { ...pics }
  // The landing page shows the app in warm green.
  if (id !== 'coral') for (const [name, pic] of Object.entries(pictures('mix'))) own[name] = pic
  for (const file of readdirSync(dir).filter((name) => name.endsWith('.svg'))) pics[file.replace('.svg', '')] = uri(new URL(file, dir))
  write(id, pics)
  for (const [from, to] of [['index', 'light'], ['dark', 'dark']]) writeFileSync(new URL(`${id}-${to}.html`, page), readFileSync(new URL(`${from}.html`, dir), 'utf8').replaceAll('../shared/', '')
    .replace(/src="(?:shots\/)?([\w-]+)\.(?:webp|svg)"/g, (_, name) => `src="${own[name] ?? pics[name]}"`)
    .replace(/`wobbo-\$\{(.*?)\}\.svg`/, (_, mood) => `(${JSON.stringify(Object.fromEntries(['puzzled', 'calm', 'happy'].map((m) => [m, pics[`wobbo-${m}`]])))})[${mood}]`))
}
