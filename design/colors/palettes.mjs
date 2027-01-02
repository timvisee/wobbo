// The colors to choose from, and everything that follows from each of them.
// `skin` is Wobbo himself, `ink` his face and the text, `accent` the buttons in the app.
// `band` is the section about the kitchen on the website, with a button in `spark`.

const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
const gam = (c) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055)
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
export function toLab(hex) {
  const [r, g, b] = rgb(hex).map(lin)
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s]
}
export const toLch = (hex) => { const [l, a, b] = toLab(hex); return [l, Math.hypot(a, b), ((Math.atan2(b, a) * 180) / Math.PI + 360) % 360] }
export function fromLch([L, C, H]) {
  const turn = (H * Math.PI) / 180
  for (let c = C; ; c -= 0.002) {
    const a = Math.max(0, c) * Math.cos(turn), b = Math.max(0, c) * Math.sin(turn)
    const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
    const out = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s]
    if (c <= 0 || out.every((x) => x > -0.0005 && x < 1.0005)) return '#' + out.map((x) => Math.round(gam(Math.min(1, Math.max(0, x))) * 255).toString(16).padStart(2, '0')).join('')
  }
}
const light = (hex) => { const [r, g, b] = rgb(hex).map(lin); return 0.2126 * r + 0.7152 * g + 0.0722 * b }
export const contrast = (a, b) => { const [x, y] = [light(a), light(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }
export const distance = (a, b) => { const p = toLab(a), q = toLab(b); return Math.round(Math.hypot(...p.map((v, i) => v - q[i])) * 100) }

export const PALETTES = {
  coral: { name: 'Coral', skin: '#ff7e67', ink: '#3a1420', accent: ['#23704f', '#6cc3a3'], band: ['#1f6f73', '#12474b'], spark: '#ffc94d' },
  apricot: { name: 'Apricot', skin: '#ffb27a', ink: '#3d1a12', shade: '#f48a5f', blush: '#ee5a5c', cheeks: 0.26, accent: ['#784b2e', '#ffbe90'], fill: true, band: ['#673459', '#43223b'], spark: '#ffd27a' },
  butter: { name: 'Butter', skin: '#ffdb6e', ink: '#3a2110', blush: '#f2953c', accent: ['#806000', '#ecc964'], band: ['#3f4a8f', '#272f60'], spark: '#ffdb6e' },
  pear: { name: 'Pear', skin: '#c2ce5e', ink: '#22290f', blush: '#8fa02a', accent: ['#5b6810', '#c5d06c'], band: ['#6b3f6a', '#452844'], spark: '#d8e27c' },
  jade: { name: 'Jade', skin: '#5fcba0', ink: '#0f2c28', blush: '#2c9c77', accent: ['#1b7153', '#70cea8'], band: ['#2b4c7e', '#1b3152'], spark: '#ffd06a' },
  lagoon: { name: 'Lagoon', skin: '#3fbdb8', ink: '#0c2b35', blush: '#148d90', accent: ['#0f6d70', '#62cbc6'], band: ['#3d437f', '#282c56'], spark: '#ffcf70' },
  periwinkle: { name: 'Periwinkle', skin: '#92a6ff', ink: '#1a1a44', blush: '#6a78ee', accent: ['#4553c2', '#a5b3ff'], band: ['#1f6a72', '#12454b'], spark: '#ffd06a' },
  orchid: { name: 'Orchid', skin: '#d993e0', ink: '#31143a', blush: '#b75fc4', accent: ['#8b3d99', '#dfa3e6'], band: ['#1f6a6c', '#124648'], spark: '#ffcf70' },
  raspberry: { name: 'Raspberry', skin: '#f0729f', ink: '#3c1029', blush: '#d83f7c', accent: ['#b02c63', '#f793b6'], band: ['#25597f', '#173a54'], spark: '#ffd06a' },

  // The second round: warmer, with rosy cheeks (`cheeks` is how clearly they show) and a belly in another tone.
  ripe: { name: 'Ripe apricot', skin: '#ffa566', ink: '#43190f', shade: '#f27650', blush: '#ee4f5e', cheeks: 0.26, accent: ['#784b2e', '#ffb27d'], fill: true, band: ['#673459', '#43223b'], spark: '#ffd27a' },
  clementine: { name: 'Clementine', skin: '#ff9d52', ink: '#401a0c', shade: '#ee6f3c', blush: '#e8453f', cheeks: 0.24, accent: ['#7a4b24', '#ffac6c'], fill: true, band: ['#2f5d4a', '#1d3d31'], spark: '#ffd27a' },
  peach: { name: 'Peach', skin: '#ffa783', ink: '#441a1c', shade: '#f27d6b', blush: '#ea4a68', cheeks: 0.26, accent: ['#784c3f', '#ffb598'], fill: true, band: ['#2b6265', '#1a4043'], spark: '#ffd68a' },
  toffee: { name: 'Toffee', skin: '#e9a05f', ink: '#38190c', shade: '#cf7a45', blush: '#d6483f', cheeks: 0.24, accent: ['#744c2b', '#eeb07a'], fill: true, band: ['#673459', '#43223b'], spark: '#ffd27a' },
  honey: { name: 'Warm butter', skin: '#ffd76a', ink: '#40210c', shade: '#f2a544', blush: '#f0653f', cheeks: 0.26, accent: ['#7a5310', '#f0cd70'], fill: true, band: ['#8a4331', '#592a1f'], spark: '#ffdf85' },
  quince: { name: 'Ripe pear', skin: '#cfcf5a', ink: '#2f2a0e', shade: '#a8ad3c', blush: '#e8743c', cheeks: 0.26, accent: ['#62601a', '#d3d374'], fill: true, band: ['#7a3f4d', '#4e2831'], spark: '#ffdf85' },
  heather: { name: 'Warm orchid', skin: '#df9ad2', ink: '#3c1438', shade: '#c273bb', blush: '#e0457c', cheeks: 0.24, accent: ['#86407c', '#e5a9da'], fill: true, band: ['#8c4a3c', '#5a2e26'], spark: '#ffd68a' },
}
/** What is on the page now. The others are from the first round. */
export const SHOWN = ['coral', 'apricot', 'ripe', 'toffee']
/** The app with a warmer green on a background of cream, which goes with every warm color. */
export const MIX = { accent: ['#4c6b35', '#a9c98a'], hue: 62 }

// Every color of the website that belongs to Wobbo, rather than to the sky, the hills or the priorities.
const SKIN = ['#ff7e67', '#ec6250', '#ff8b76', '#ff7a63', '#ffa08e', '#ffd9cf', '#ffb3a3']
const BLUSH = ['#f4543f']
const NEUTRAL = ['#fff8f5', '#3a1420', '#1e0c13', '#ffe6de', '#76505a', '#cfa8a3', '#f0d9d1', '#47232d', '#2c141c', '#2e111a', '#260d15', '#fff1ec', '#7a2c1a', '#8a7479', '#a98a8b', '#2a1117', '#0b0406', '#6a4149', '#ffe9e2', '#2a121a', '#14070c', '#dbb0a8', '#270b14', '#26111a', '#250a13', '#4a2029', '#64303b', '#4a1b29', '#41202b', '#e9c9bf', '#55303a', '#fffaf6']

/** What each color of today becomes. Keeps how light everything is, so that it reads as well as it does now. */
export function swaps(id) {
  const p = PALETTES[id]
  if (id === 'coral') return {}
  const [L, C, H] = toLch(p.skin), [bl, bc] = toLch('#ff7e67'), [, ic, ih] = toLch(p.ink), map = {}
  for (const hex of SKIN) { const [l, c, h] = toLch(hex); map[hex] = fromLch([Math.min(0.97, L + (l - bl)), (C * c) / bc, H + (h - 32) * 0.3]) }
  for (const hex of BLUSH) map[hex] = p.blush
  for (const hex of NEUTRAL) {
    const [l, c] = toLch(hex)
    map[hex] = fromLch([l, l > 0.6 ? c * 0.95 : c * Math.min(1, ic / 0.06), l > 0.6 ? H : ih])
  }
  map['#ff7e67'] = p.skin
  if (p.shade) map['#ec6250'] = p.shade
  map['#3a1420'] = p.ink
  map['#23704f'] = MIX.accent[0]
  map['#6cc3a3'] = MIX.accent[1]
  map['#1f6f73'] = p.band[0]
  map['#12474b'] = p.band[1]
  return map
}
/** Replaces them, also when something like transparency follows. */
export function recolor(text, id) {
  const map = swaps(id), { cheeks } = PALETTES[id]
  if (cheeks) text = text.replace('fill="#F4543F" opacity="0.35"', `fill="#F4543F" opacity="${cheeks}"`).replace('.blush { fill: #f4543f; opacity: 0.3; }', `.blush { fill: #f4543f; opacity: ${cheeks}; }`).replace('#f4543f2e', '#f4543f' + Math.round(cheeks * 190).toString(16))
  return text.replace(/#[0-9a-f]{6}(?=[0-9a-f]{2}\b|\b)/gi, (hex) => map[hex.toLowerCase()] ?? hex)
}
