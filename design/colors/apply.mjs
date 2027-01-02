// Gives the real files the color that was picked. Was run once: node design/colors/apply.mjs
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { PALETTES, fromLch, swaps, toLch } from './palettes.mjs'
const root = new URL('../../', import.meta.url), p = PALETTES.ripe, dry = process.argv.includes('--dry')
const map = { ...swaps('ripe'), '#f0705c': p.shade, '#ff8b76': p.skin }
const [, , skinH] = toLch(p.skin), [, inkC, inkH] = toLch(p.ink)
const files = execFileSync('git', ['ls-files', 'website', 'design/mascot', 'design/logo', 'design/app-icons/wink.svg', 'design/preview', 'web/src/ui/Mascot.svelte', 'web/src/ui/Weather.svelte', 'web/public/icon.svg', 'web/screenshots'], { cwd: root, encoding: 'utf8' })
  .split('\n').filter((file) => /\.(html|css|js|mjs|svg|svelte)$/.test(file) && !/demo\.js$/.test(file))
const left = {}
for (const file of files) {
  const old = readFileSync(new URL(file, root), 'utf8')
  const text = old.replace(/(#F4543F"[^>]*? opacity=")0?\.3[05]?"/gi, `$1${p.cheeks}"`)
    .replace('.blush { fill: #f4543f; opacity: 0.3; }', `.blush { fill: #f4543f; opacity: ${p.cheeks}; }`).replace('#f4543f2e', '#f4543f' + Math.round(p.cheeks * 190).toString(16))
    .replace('.teal .button { background: #ffc94d;', `.teal .button { background: ${p.spark};`)
    .replace(/#[0-9a-f]{6}(?=[0-9a-f]{2}\b|\b)/gi, (hex) => {
      let to = map[hex.toLowerCase()]
      // Browns and creams that are only in these styles.
      if (!to && /(features|kitchen|tour|lost)\.css$/.test(file)) {
        const [l, c, h] = toLch(hex.toLowerCase())
        if (c > 0.008 && (h < 45 || h > 340) && (c < 0.075 || hex === '#f4745d')) to = hex === '#f4745d' ? p.shade : fromLch([l, l > 0.6 ? c * 0.95 : c * Math.min(1, inkC / 0.06), l > 0.6 ? skinH : inkH])
      }
      if (!to) { const [, c, h] = toLch(hex.toLowerCase()); if (c > 0.008 && (h < 45 || h > 340)) (left[hex.toLowerCase()] ??= new Set()).add(file); return hex }
      return /[A-F]/.test(hex) ? to.toUpperCase() : to
    })
  if (text !== old) { console.log(file); if (!dry) writeFileSync(new URL(file, root), text) }
}
console.log('Left as they are:', Object.entries(left).map(([hex, where]) => `${hex} ${[...where].join(' ')}`).join('\n'))
