// Draws the pictures that chat apps show for links, and those that the server adds a name to.
// Run it from web/, as that has the browser: node ../design/preview/make.mjs
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const { chromium } = createRequire(`${process.cwd()}/`)('@playwright/test')
const at = (path) => new URL(`../../${path}`, import.meta.url)
const font = readFileSync(at('website/assets/young-serif.woff2')).toString('base64')

const INK = '#3A1420', CORAL = '#FF8B76', DEEP = '#F0705C', CREAM = '#FFF6EE'
const face = (x, y, size, color = INK) => `<g transform="translate(${x} ${y}) scale(${size / 512})" fill="none" stroke="${color}" stroke-width="40" stroke-linecap="round" stroke-linejoin="round">
  <circle cx="172" cy="206" r="34" fill="${color}" stroke="none"/><path d="M282 206l34 34 68-76M150 316c50 74 162 74 212 0"/></g>`
const task = (x, y, width, done, color = INK, size = 1) => `<g transform="translate(${x} ${y}) scale(${size})" stroke-linecap="round" stroke-linejoin="round" fill="none">
  <circle r="19" stroke="${color}" stroke-width="6" ${done ? `fill="${color}"` : ''}/>${done ? `<path d="M-8 0l6 7 11-13" stroke="${CREAM}" stroke-width="5.5"/>` : ''}
  <path d="M46 0h${width}" stroke="${done ? '#D9BDB4' : INK}" stroke-width="15"/></g>`

const shared = `<g transform="rotate(-5 300 315)">
  <rect x="112" y="112" width="380" height="430" rx="34" fill="${DEEP}"/><rect x="96" y="92" width="380" height="430" rx="34" fill="${CREAM}"/>
  ${face(112, 92, 150)}${task(156, 278, 200, true, '#2F8F6B')}${task(156, 358, 215, false, '#D9503C')}${task(156, 438, 150, false)}</g>`
const wall = `<path d="M292 92L190 150M292 92L394 150" stroke="${INK}" stroke-width="7" stroke-linecap="round"/><circle cx="292" cy="92" r="12" fill="${INK}"/>
  <rect x="62" y="142" width="460" height="330" rx="30" fill="${DEEP}" transform="translate(12 16)"/><rect x="62" y="142" width="460" height="330" rx="30" fill="${INK}"/><rect x="82" y="162" width="420" height="290" rx="15" fill="${CREAM}"/>
  ${face(82, 160, 104)}<path d="M292 250v172" stroke="#EBD3C8" stroke-width="5" stroke-linecap="round"/>
  ${[[118, 284, 150, true, '#2F8F6B'], [118, 342, 120, false, '#D9503C'], [118, 400, 160, false], [326, 284, 140, false, '#D08A1E'], [326, 342, 130, true, '#2F8F6B'], [326, 400, 150, false]].map(([x, y, w, d, c]) => task(x, y, w, d, c, 0.72)).join('')}`
const invite = `<g transform="rotate(-4 290 330)">
  <path d="M84 268L290 120L496 268V520H84z" fill="${DEEP}" stroke="${DEEP}" stroke-width="36" stroke-linejoin="round"/>
  <rect x="130" y="88" width="320" height="380" rx="26" fill="${CREAM}"/>${face(170, 92, 240)}
  <path d="M84 284L290 418L496 284V520H84z" fill="#FFB3A3" stroke="#FFB3A3" stroke-width="36" stroke-linejoin="round"/>
  <path d="M84 284L290 418L496 284" fill="none" stroke="${INK}" stroke-width="9" stroke-linejoin="round" stroke-linecap="round"/></g>`
// The drawing is in the middle of the left side, and the text with the logo below it in the
// middle of its height. With a name, the server draws that in the same way, see src/preview.rs.
const MIDDLE = 315, LOGO = 56
const logo = `${face(-17, -22, 98)}<text x="86" y="44" font-size="46">Wobbo</text>`
const words = (lines) => {
  const cap = 62, step = 96, gap = 46, height = cap + step * (lines.length - 1) + gap + LOGO
  const top = MIDDLE - height / 2
  return `<g font-size="88">${lines.map((line, i) => `<text x="620" y="${top + cap + i * step}">${line}</text>`).join('')}</g><g transform="translate(620 ${top + height - LOGO})">${logo}</g>`
}
const middle = (drawing) => `<g id="drawing">${drawing}</g>`
const pictures = {
  'web/public/preview/wobbo': `${face(330, -53, 525)}<text x="600" y="535" text-anchor="middle" font-size="160">Wobbo</text>`,
  'src/preview/logo': logo,
}
for (const [name, drawing, lines] of [['shared', shared, ['A list', 'to share']], ['wall', wall, ['On the', 'wall']], ['invite', invite, ['You’re', 'invited']]]) {
  pictures[`web/public/preview/${name}`] = middle(drawing) + words(lines)
  pictures[`src/preview/${name}`] = middle(drawing)
}

const browser = await chromium.launch()
const page = await browser.newPage({ viewport: { width: 1200, height: 630 } })
for (const [name, drawing] of Object.entries(pictures)) {
  await page.setContent(`<style>@font-face{font-family:S;src:url(data:font/woff2;base64,${font})}body{margin:0}</style><svg width="1200" height="630" viewBox="0 0 1200 630" style="display:block;font-family:S" fill="${INK}"><rect width="1200" height="630" fill="${CORAL}"/>${drawing}</svg>`)
  await page.evaluate(async (middle) => {
    await document.fonts.ready
    const drawing = document.getElementById('drawing')
    if (!drawing) return
    const { x, y, width, height } = drawing.getBBox()
    drawing.setAttribute('transform', `translate(${315 - x - width / 2} ${middle - y - height / 2})`)
  }, MIDDLE)
  await page.screenshot({ path: at(`${name}.png`).pathname, clip: name.endsWith('logo') ? { x: 0, y: 0, width: 260, height: LOGO } : undefined })
}
await browser.close()
