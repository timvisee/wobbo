// Writes the page to compare the colors on, after site.mjs and shots.mjs.
import { readFileSync, writeFileSync } from 'node:fs'
import { MIX, PALETTES, SHOWN, contrast, distance, recolor, toLch } from './palettes.mjs'
// The leading colors of the icons in the US App Store, sampled on 2 January 2027. Apps with a rainbow or no color at all are left out.
const OTHERS = Object.entries({ Todoist: 'ff5a53', Superlist: 'ff4f2e', TeuxDeux: 'f41d12', Asana: 'ff594b', Structured: 'fe9c99', Sunsama: 'f58b54', Headspace: 'fe7300', OurHome: 'ff9800', Donetick: 'fbbd70', 'Google Keep': 'ffd51a', 'Goblin Tools': 'cce969', Duolingo: '59cc02', Evernote: '02a52d', Flatastic: '27ae60', Nipto: '67bc98', Homey: '35d7a7 4bcace', 'Bring!': '28a69a', Sweepy: '2fc7ff', AnyList: '17acec', Nextcloud: '01acfb', 'Remember The Milk': '017bc4', 'Microsoft To Do': '3697ea', Tody: '60a4e9', 'Any.do': '3196ff', 'Things 3': '4d92f9', 'Google Tasks': '3488ff', Trello: '1458bc', Vikunja: '1872fe', TickTick: '527cff', Tiimo: 'b49bfe', 'Me+': 'c8aafe', Habitica: '9767f7', Akiflow: '9417f9' })
  .map(([name, hex]) => ({ name, colors: hex.split(' ').map((h) => '#' + h) }))
const WORDS = {
  coral: { mood: 'What you have now', good: 'Warm and familiar.', bad: 'Seven apps are around it, among them Todoist and Asana, and it has the tension of red.' },
  apricot: { mood: 'The softest and lightest', good: 'The most relaxed of the three. With cheeks and a second tone he’s a lot less flat than in round one.', bad: 'Donetick, a self-hosted chore app with a smiling face, has nearly the same color. On a light background he stands out the least.' },
  ripe: { mood: 'Apricot with some sun on it', good: 'Clearly livelier than the first apricot, and still soft. Twice as far from Donetick, and no app is closer than 6. With plum next to it, it feels like the end of a warm day.', bad: 'Orange stays a popular area: four apps are at 6 or 7, so the face has to do some of the work.' },
  toffee: { mood: 'Blanket and a cup of tea', good: 'The coziest and most earthy, and the furthest from Donetick.', bad: 'Duller on a screen, so it motivates less and can get boring. Sunsama is the nearest.' },
}
const css = { page: ['#fff8f5', '#1e0c13'], ink: ['#3a1420', '#ffe6de'], soft: ['#76505a', '#cfa8a3'], line: ['#f0d9d1', '#47232d'], card: ['#ffffff', '#2c141c'], tint: ['#ffe9e2', '#2a121a'], button: ['#3a1420', '#ff8b76'], onbutton: ['#fff1ec', '#3a1420'], skin: ['#ff7e67', '#ff7e67'], face: ['#3a1420', '#3a1420'] }
const data = SHOWN.map((id) => [id, PALETTES[id]]).map(([id, p]) => ({
  id, name: p.name, skin: p.skin, ink: p.ink, blush: p.blush ?? '#f4543f', cheeks: p.cheeks ?? 0.18, accent: id === 'coral' ? p.accent : MIX.accent, band: p.band[0], spark: p.spark, ...WORDS[id], hue: toLch(p.skin)[2],
  vars: [0, 1].map((i) => Object.fromEntries(Object.entries(css).map(([k, v]) => [k, recolor(v[i], id)]))),
  face: contrast(p.ink, p.skin).toFixed(1), text: contrast((id === 'coral' ? p : MIX).accent[0], '#ffffff').toFixed(1), overdue: distance((id === 'coral' ? p : MIX).accent[0], '#ad2c30'),
  around: OTHERS.filter((o) => distance(p.skin, o.colors[0]) <= 12).length,
  near: OTHERS.map((o) => { const all = o.colors.map((c) => [distance(p.skin, c), c]).sort((a, b) => a[0] - b[0])[0]; return { name: o.name, color: all[1], far: all[0] } }).sort((a, b) => a.far - b.far).slice(0, 3),
}))
const others = OTHERS.map((o) => ({ name: o.name, color: o.colors[0], hue: toLch(o.colors[0])[2] }))
const html = readFileSync(new URL('page.html', import.meta.url), 'utf8').replace('/*DATA*/', () => `const ALL = ${JSON.stringify(data)}\nconst OTHERS = ${JSON.stringify(others)}`)
writeFileSync(new URL('out/index.html', import.meta.url), html)
for (const d of data) console.log(d.name, d.near.map((n) => `${n.name} ${n.far}`).join(', '), '| overdue', d.overdue)
