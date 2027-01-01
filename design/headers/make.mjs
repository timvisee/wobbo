// Draws the headers for projects. Run `node design/headers/make.mjs` after a change, which
// writes them for the website and the Android app.

import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { Drawing } from './draw.mjs'
import { things } from './things.mjs'

const GROUND = 184
/** Things next to each other, with the most important ones in the middle as phones only show that. */
const row = (d, list) => list.forEach(([name, x, options = {}]) => d.at(x, options.y ?? GROUND, typeof name === 'string' ? things[name] : name, options))
const ground = (d, shade = 'near') => d.rect(shade, 0, GROUND, 1600, 16)
/** Large soft shapes, so that a wall isn't empty. */
const soft = (d) => { for (const [x, r] of [[120, 130], [460, 90], [800, 165], [1130, 100], [1470, 140]]) d.dot('far', x, 200, r, 0.38) }
const wall = (d) => { for (let x = 30; x < 1600; x += 60) for (let y = 30; y < 180; y += 50) d.dot('far', x + (y % 100 ? 30 : 0), y, 3, 0.7) }
const hills = (d) => d.land('far', [140, 118, 142, 112, 136, 120, 144], 0.7).land('mid', [168, 156, 170, 154, 168, 160, 172], 0.45)

/** Scatters something over everything, without clumps. */
function scatter(d, step, draw) {
  let i = 0
  for (let y = step * 0.35, odd = 0; y < 200 + step / 2; y += step * 0.82, odd++)
    for (let x = odd % 2 ? step * 0.5 : 0; x < 1600 + step / 2; x += step) d.at(x + d.between(-0.16, 0.16) * step, y + d.between(-0.14, 0.14) * step, (d) => draw(d, i++), { turn: d.between(0, 360) })
}
const SHADES = ['near', 'mid', 'far', 'pop', 'glow', 'paper']

const SCENES = {
  hills: ['Hills', 'home countryside nature landscape sun', (d) => {
    const mid = [158, 138, 158, 130, 156, 136, 156]
    d.sun(960, 60, 28).cloud('paper', 560, 62, 0.9, 0.7).cloud('paper', 1220, 56, 1.1, 0.7).cloud('paper', 200, 58, 0.8, 0.7)
    d.land('far', [122, 98, 120, 92, 122, 94, 120, 104])
    for (const [x, size] of [[240, 0.95], [282, 0.72], [655, 0.72], [692, 0.95], [905, 0.9], [1290, 0.75], [1330, 1], [1372, 0.8]]) d.at(x, d.height(mid, x) + 3, things.tree, { size })
    d.at(800, 134, things.house, { size: 0.76 }).land('mid', mid)
    // From the door to the foot of the hill, wider where it's closer.
    d.path('far', 'M797 130C800 144 776 150 782 164C786 176 806 182 812 200H842C838 180 806 174 804 163C802 151 812 144 804 130Z', 0.9)
    d.land('near', [178, 186, 172, 190, 172, 186, 176])
  }],
  mountains: ['Mountains', 'alps hiking climbing adventure goals', (d) => {
    const near = [176, 184, 172, 182, 170, 182, 174]
    d.sun(640, 56, 24).cloud('paper', 975, 40, 0.75, 0.7).cloud('paper', 270, 50, 0.8, 0.7)
    // Down to the very bottom, behind the land.
    for (const [x, size] of [[120, 1.2], [420, 1.35], [760, 1.15], [1060, 1.35], [1390, 1.25]]) d.at(x, 200, (d) => d.path('far', 'M0-120L96 0H-96z').path('paper', 'M0-120L24-90L10-96L0-82L-10-96L-24-90z'), { size })
    for (const [x, size] of [[250, 1.02], [590, 0.93], [890, 1.3], [1230, 0.98], [1540, 1.08]]) d.at(x, 200, things.mountain, { size })
    for (let x = 20; x < 1600; x += 58) { const at = x + d.between(-16, 16); d.at(at, d.height(near, at) + 2, things.tree, { size: d.between(0.4, 0.75) }) }
    d.land('near', near)
  }],
  forest: ['Forest', 'woods trees nature walk camping', (d) => {
    const near = [184, 188, 183, 188, 184, 188, 183]
    d.sun(830, 66, 30)
    d.land('mid', [172, 168, 173, 168, 173, 168, 172])
    for (const [shade, y, step, size] of [['far', 166, 46, 1.5], ['mid', 188, 54, 1.45], ['near', 0, 74, 1.2]])
      for (let x = -10; x < 1620; x += step) if (shade !== 'near' || Math.abs(x - 815) > 120) {
        const at = x + d.between(-9, 9)
        // Those in front stand on a stem.
        d.at(at, shade === 'near' ? d.height(near, Math.max(0, Math.min(1599, at))) - 14 : y, (d) => d.path(shade, 'M0-76L15-48H8L21-22H12L27 0H-27L-12-22H-21L-8-48H-15Z'), { size: size * d.between(0.78, 1.12) })
        if (shade === 'near') d.rect(shade, at - 4, d.height(near, Math.max(0, Math.min(1599, at))) - 15, 8, 20)
      }
    d.land('near', near)
  }],
  waves: ['Waves', 'sea ocean water boat sailing holiday summer', (d) => {
    d.sun(690, 92, 34).cloud('paper', 1080, 60, 1, 0.75).cloud('paper', 360, 66, 0.9, 0.75)
    const wave = (shade, y, half, high) => d.path(shade, `M-${half} ${y}${`q${half / 2}-${high} ${half} 0`.repeat(Math.ceil(1700 / half) + 1)}V200H-${half}Z`)
    wave('far', 116, 90, 14)
    d.at(908, 130, (d) => d.path('paper', 'M4-84V-14H54Z').path('pop', 'M-4-72V-14H-38Z').rect('near', -2, -88, 4, 80).path('near', 'M-50-8H60L42 16H-32Z'), { turn: -4 })
    d.at(1330, 120, (d) => d.path('paper', 'M3-40V-8H26Z').path('near', 'M-22-5H28L20 6H-14Z'))
    wave('mid', 146, 130, 20)
    wave('near', 176, 170, 20)
    d.line('paper', 'M640 150q20-8 40 0M1000 148q20-8 40 0M420 152q20-8 40 0M1240 152q20-8 40 0', 3.5, 0.6)
  }],
  beach: ['Beach', 'holiday summer vacation palm sun sea', (d) => {
    d.sun(600, 64, 28).cloud('paper', 1000, 56, 0.9, 0.75).path('mid', 'M0 112H1600V160H0Z').line('paper', 'M120 128h60M420 136h80M900 126h60M1180 138h90', 3.5, 0.6)
    d.land('glow', [158, 146, 156, 142, 154, 146, 160])
    row(d, [['palm', 330, { y: 170 }], ['palm', 400, { y: 176, size: 0.75, flip: true }], ['umbrella', 810, { y: 176 }], ['shell', 930, { y: 182, size: 0.7 }], ['palm', 1230, { y: 172, flip: true }], ['umbrella', 1380, { y: 180, size: 0.8 }], ['ball', 700, { y: 184, size: 0.7 }], ['shell', 560, { y: 186, size: 0.5 }], ['umbrella', 130, { y: 182, size: 0.85 }]])
  }],
  desert: ['Desert', 'cactus sand western dry', (d) => {
    d.sun(860, 82, 38).land('far', [134, 112, 136, 120, 138, 110, 130]).land('mid', [158, 148, 162, 146, 160, 150, 162], 0.7)
    for (const [x, y, size] of [[250, 176, 1], [690, 176, 1.15], [1010, 180, 0.7], [1310, 174, 1.05], [480, 182, 0.55]]) d.at(x, y, (d) => d.line('near', 'M0 0V-78M0-28H-22V-52M0-40H22V-62', 15), { size })
    d.land('near', [184, 174, 182, 172, 184, 176, 182])
  }],
  garden: ['Garden', 'flowers plants spring yard outside', (d) => {
    d.sun(1010, 54, 24).cloud('paper', 560, 50, 0.8, 0.7).land('far', [150, 128, 146, 130, 150, 126, 146])
    for (let i = 0, x = 40; x < 1600; x += 62, i++) {
      const high = 58 + ((i * 37) % 60), shade = ['pop', 'paper', 'glow'][i % 3]
      d.at(x + ((i * 17) % 20), 188, (d) => {
        d.line('mid', `M0 0V-${high}`, 4).path('mid', 'M0-12C-26-12-32-30-33-40C-12-40 0-30 0-12ZM0-26C22-26 28-40 29-50C10-50 0-42 0-26Z')
        d.at(0, -high, (d) => {
          if (i % 3 === 0) d.path(shade, 'M-16-24L-7-15L0-28L7-15L16-24V-4C16 7 8 12 0 12S-16 7-16-4Z')
          else { for (let turn = 0; turn < 360; turn += 60) d.at(0, 0, (d) => d.oval(shade, 0, -13, 7, 11), { turn }); d.dot('near', 0, 0, 6.5) }
        })
      })
    }
    d.land('near', [186, 178, 186, 180, 186, 178, 184])
  }],
  city: ['City', 'town buildings office skyline street', (d) => {
    d.sun(700, 58, 26)
    for (let x = 0, i = 0; x < 1600; i++) { const w = 70 + ((i * 53) % 50), h = 92 + ((i * 71) % 68); d.rect('far', x, 200 - h, w, h); x += w + 8 }
    for (let x = 14, i = 0; x < 1600; i++) {
      const w = 62 + ((i * 41) % 46), h = 58 + ((i * 67) % 82), top = 200 - h, shade = ['near', 'mid', 'pop', 'near', 'mid'][i % 5]
      d.rect(shade, x, top, w, h, 2)
      if (i % 3 === 1) d.rect(shade, x + w / 2 - 1.5, top - 20, 3, 22)
      else if (i % 3 === 2) d.path(shade, `M${x} ${top + 1}l${w / 2}-20l${w / 2} 20z`)
      for (let y = top + 13; y < 184; y += 19) for (let px = x + 11, j = 0; px < x + w - 14; px += 18, j++) if ((i * 7 + y + j * 5) % 4) d.rect((i + y + j * 3) % 5 ? 'sky' : 'glow', px, y, 8, 10, 1)
      x += w + 16 + ((i * 29) % 26)
    }
  }],
  stars: ['Night', 'stars moon sky dream sleep evening', (d) => {
    d.rect('near', 0, 0, 1600, 200).path('mid', 'M0 20C300 140 560 10 860 90S1400 20 1600 90V150C1300 90 1100 170 800 140S260 190 0 90Z', 0.3)
    d.path('glow', 'M812 34a42 42 0 1 0 36 64a35 35 0 0 1-36-64z')
    for (const points of ['205 88L268 58L338 74L396 44L452 80L398 110L338 74', '1002 60L1058 92L1122 78L1176 112L1238 70', '560 130L610 96L668 112']) {
      d.line('mid', 'M' + points, 1.5, 0.9)
      for (const point of new Set(points.split('L'))) { const [x, y] = point.split(' ').map(Number); d.dot('glow', x, y, 4) }
    }
    for (let i = 0; i < 46; i++) d.dot('paper', (i * 137.5) % 1600, (i * 61.8) % 158, 1.2 + (i % 3) * 0.6, 0.75)
    for (const [x, y, r] of [[520, 52, 12], [1330, 128, 11], [110, 130, 10], [1480, 44, 12], [930, 132, 9]]) d.star('glow', x, y, r)
    d.land('mid', [178, 166, 180, 168, 182, 166, 178], 0.55)
  }],
  space: ['Space', 'planets rocket stars science future', (d) => {
    d.rect('near', 0, 0, 1600, 200)
    for (let i = 0; i < 60; i++) d.dot('paper', (i * 137.5) % 1600, (i * 61.8) % 200, 1 + (i % 3) * 0.6, 0.7)
    const planet = (x, y, r, shade, band) => d.dot(shade, x, y, r).path(band, `M${x - r} ${y}a${r} ${r} 0 0 0 ${r * 0.3} ${r * 0.7}Q${x + r * 0.3} ${y + r * 0.2} ${x + r * 0.95} ${y - r * 0.3}A${r} ${r} 0 0 0 ${x + r * 0.7} ${y - r * 0.7}Q${x} ${y - r * 0.1} ${x - r} ${y}Z`, 0.45)
    planet(930, 104, 50, 'pop', 'paper'); d.at(930, 104, (d) => d.path('glow', 'M-50-8C-96 4-88 16 0 12S96-12 49-12C76-8 62 0 0 2S-76 2-50-8z'), { turn: -12 })
    planet(330, 72, 30, 'mid', 'far'); planet(1310, 142, 64, 'mid', 'far'); planet(1130, 46, 13, 'glow', 'pop'); planet(90, 158, 40, 'pop', 'glow'); planet(560, 160, 11, 'far', 'paper')
    d.at(690, 138, things.rocket, { turn: 42, size: 0.92 })
    for (const [x, y] of [[780, 42], [480, 44], [1480, 50], [220, 150]]) d.star('glow', x, y, 11)
  }],
  winter: ['Winter', 'snow christmas cold skiing holidays', (d) => {
    d.land('far', [120, 96, 122, 92, 118, 98, 124]).land('mid', [152, 138, 150, 132, 148, 140, 152], 0.55)
    for (const [x, size] of [[120, 1.1], [180, 0.8], [520, 1], [575, 0.72], [980, 1.15], [1040, 0.8], [1380, 1], [1440, 0.75]]) d.at(x, 178, (d) => d.path('near', 'M0-96L26-56H14L36-20H18L44 8H-44L-18-20H-36L-14-56H-26Z').path('paper', 'M0-96L20-65L9-69L0-60L-9-69L-20-65ZM-30-10L-18-20H-36zM30-10L18-20H36z'), { size })
    d.land('paper', [182, 166, 180, 164, 178, 168, 182])
    d.at(780, 178, (d) => d.dot('paper', 0, -22, 26).dot('paper', 0, -60, 18).path('near', 'M-15-76H15V-80H10V-98H-10V-80H-15z').path('pop', 'M0-62L20-57L0-55z').dot('near', -7, -66, 2.5).dot('near', 7, -66, 2.5).path('pop', 'M-17-50C-8-42 8-42 17-50L18-43C8-35-8-35-18-43z').line('near', 'M-24-30L-48-48M24-30L48-50', 3.5), { size: 1.05 })
    for (let i = 0; i < 54; i++) d.dot('paper', (i * 137.5) % 1600, (i * 47.3) % 168, 2 + (i % 3), 0.9)
  }],
  camping: ['Camping', 'tent fire outdoors adventure trip', (d) => {
    d.path('glow', 'M1010 34a24 24 0 1 0 22 36a20 20 0 0 1-22-36z').land('far', [120, 92, 116, 84, 118, 96, 122]).land('mid', [156, 140, 152, 138, 154, 142, 156], 0.6)
    for (let i = 0; i < 22; i++) d.star('glow', (i * 173) % 1600, 14 + ((i * 37) % 70), 4 + (i % 3) * 2, 0.9)
    for (const x of [90, 140, 400, 450, 500, 1090, 1150, 1210, 1480, 1530]) d.at(x, 180, things.tree, { size: 1 + (x % 7) / 12 })
    ground(d); row(d, [['tent', 720, { size: 1.12 }], ['fire', 880], ['backpack', 980, { size: 0.75 }], ['tent', 280, { size: 0.85 }], ['tent', 1360, { size: 0.9 }]])
  }],
  road: ['Road trip', 'car van travel drive vacation', (d) => {
    d.sun(620, 62, 26).cloud('paper', 1000, 54, 0.9, 0.7).cloud('paper', 300, 60, 0.9, 0.7); hills(d)
    for (const x of [110, 470, 560, 1080, 1180, 1500]) d.at(x, 168, things.round(x % 20 ? 'mid' : 'near'), { size: 0.9 })
    d.rect('near', 0, 166, 1600, 34); for (let x = 20; x < 1600; x += 90) d.rect('paper', x, 181, 46, 4, 2, 0.8)
    row(d, [['van', 800, { y: 176, size: 1.05 }], ['car', 330, { y: 176, size: 0.9 }], ['car', 1310, { y: 176, size: 0.9 }], [(d) => d.rect('near', -3, -70, 6, 70).path('pop', 'M-34-76H24L38-62L24-48H-34z'), 950, { y: 168 }]])
  }],
  balloons: ['Balloons', 'hot air flying dream adventure sky', (d) => {
    for (const [x, y, size] of [[200, 60, 1.1], [520, 130, 1.3], [1060, 80, 1.2], [1420, 130, 1.4], [760, 190, 1.8]]) d.cloud('paper', x, y, size, 0.75)
    const balloon = (shade, stripe) => (d) => d.line('near', 'M-20-34L-9 0M20-34L9 0', 2).path(shade, 'M0-118C56-118 58-62 22-32H-22C-58-62-56-118 0-118z').path(stripe, 'M0-118C26-118 28-62 11-32H-11C-28-62-26-118 0-118z').rect('near', -11, -4, 22, 15, 3)
    for (const [x, y, size, a, b] of [[850, 146, 1.1, 'pop', 'paper'], [690, 112, 0.62, 'mid', 'glow'], [330, 138, 0.92, 'mid', 'paper'], [1010, 106, 0.5, 'near', 'pop'], [1240, 148, 1, 'near', 'glow'], [80, 120, 0.6, 'pop', 'glow'], [1510, 104, 0.6, 'pop', 'paper']]) d.at(x, y, balloon(a, b), { size })
    d.land('mid', [186, 176, 188, 178, 190, 176, 186])
  }],
}

const THEMES = {
  kitchen: ['Kitchen', 'cooking food recipes dinner', (d) => {
    wall(d); d.line('near', 'M500 42H716M884 42H1100M120 42H330M1270 42H1480', 4)
    for (const x of [140, 524, 908, 1290]) for (const [i, draw] of [
      (d) => d.rect('near', -2, 0, 4, 36).path('near', 'M-16 34H16V54C16 64 8 68 0 68S-16 64-16 54z'), (d) => d.rect('mid', -2, 0, 4, 30).oval('mid', 0, 48, 12, 19), (d) => d.rect('near', -2, 0, 4, 30).ring('near', 0, 52, 21, 6).dot('mid', 0, 52, 19), (d) => d.rect('pop', -3, 0, 6, 44, 2).rect('near', -9, 42, 18, 32, 3),
    ].entries()) d.at(x + i * 56, 42, draw)
    ground(d); row(d, [['pot', 800], ['bottle', 920], ['mug', 672], ['plant', 1010], ['jar', 590], ['pan', 1150], ['jar', 1260], ['bottle', 1310], ['plant', 1440], ['mug', 480], ['pan', 330], ['bottle', 220], ['jar', 160], ['plant', 60]])
  }],
  home: ['Living room', 'house home sofa interior furniture', (d) => {
    wall(d); ground(d)
    row(d, [['sofa', 800], ['floorlamp', 920], ['plant', 666, { size: 1.1 }], [things.frame('pop'), 756, { y: 92, size: 0.8 }], [things.frame('mid'), 836, { y: 92, size: 0.8 }], ['books', 1060], ['plant', 1170, { size: 1.2 }], ['sofa', 1360], [things.frame('mid'), 1360, { y: 96 }], ['floorlamp', 1490], ['books', 530], ['cactus', 440], ['sofa', 250], [things.frame('pop'), 250, { y: 96 }], ['floorlamp', 110]])
  }],
  work: ['Desk', 'work office job computer business', (d) => {
    soft(d); ground(d)
    row(d, [['screen', 800, { size: 1.05 }], ['lamp', 690, { flip: true }], ['mug', 905], ['plant', 985], ['pencils', 620], ['laptop', 1130], ['pile', 1260], ['calendar', 1370], ['lamp', 1480], ['clipboard', 520], ['pile', 400], ['cactus', 300], ['laptop', 170], ['mug', 60]])
  }],
  paper: ['To-do lists', 'paper notes planning checklist writing', (d) => {
    for (const [x, y, turn, kind] of [[210, 168, -11, 0], [470, 178, 7, 1], [1180, 180, -8, 1], [1420, 166, 10, 0], [800, 174, -3, 2], [1000, 196, 9, 0], [630, 200, -14, 0], [60, 190, 6, 1]].sort((a, b) => a[3] - b[3])) d.at(x, y, (d) => {
      d.rect('near', -110, -118, 228, 230, 6, 0.16).rect(kind === 1 ? 'glow' : 'paper', -116, -126, 228, 230, 6)
      if (kind === 1) d.line('mid', 'M-92-88H88M-92-62H88M-92-36H40M-92-10H70', 5, 0.6)
      else for (let i = 0; i < 4; i++) { const top = -96 + i * 28; if (i < kind + 1) d.rect('pop', -96, top, 17, 17, 5).line('paper', `M-92 ${top + 9}l4 4 7-8`, 3); else d.rect('mid', -94.5, top + 1.5, 14, 14, 4).rect('paper', -91.500, top + 4.5, 8, 8, 2); d.line('mid', `M-66 ${top + 9}H${[74, 34, 88, 50][i]}`, 5, 0.6) }
    }, { turn })
    d.at(900, 120, (d) => d.rect('pop', -8, -88, 16, 130).rect('near', -8, -100, 16, 14, 3).path('glow', 'M-8 42H8L0 66z').path('near', 'M-3 57H3L0 66z'), { turn: 38 })
  }],
  books: ['Books', 'reading study school library learning', (d) => {
    wall(d); ground(d); d.rect('near', 0, 88, 1600, 7)
    for (const [floor, limit, seed] of [[88, 74, 3], [184, 82, 11]]) { d.seed = seed * 99; for (let x = 8; x < 1590;) {
      const kind = d.random()
      if (kind < 0.09) { d.at(x + 32, floor, d.random() < 0.5 ? things.plant : things.cactus, { size: floor < 100 ? 0.6 : 0.72 }); x += 66; continue }
      if (kind < 0.15) { d.at(x + 34, floor, things.pile, { size: 0.68 }); x += 70; continue }
      const w = d.between(13, 26), h = d.between(limit * 0.68, limit), shade = d.pick(['near', 'mid', 'pop', 'mid', 'glow', 'paper']), band = shade === 'paper' || shade === 'glow' ? 'mid' : 'paper'
      d.rect(shade, x, floor - h, w, h, 2).rect(band, x, floor - h + 10, w, 4, 0, 0.8).rect(band, x, floor - 14, w, 3, 0, 0.8); x += w + 2
    } }
  }],
  code: ['Code', 'programming computer software development tech', (d) => {
    d.rect('near', 0, 0, 1600, 200)
    for (const [x, y, lines, seed] of [[40, 26, 8, 5], [560, 22, 9, 23], [1110, 30, 8, 41]]) { d.seed = seed * 321; d.rect('mid', x, y, 470, 220, 10, 0.35); for (const [i, shade] of ['pop', 'glow', 'far'].entries()) d.dot(shade, x + 20 + i * 18, y + 17, 5)
      let deep = 0; for (let i = 0; i < lines; i++) { let px = x + 24 + deep * 26; for (let j = 0, n = 1 + Math.floor(d.random() * 4); j < n; j++) { const w = d.between(24, 92); d.rect(d.pick(['far', 'far', 'pop', 'glow', 'paper']), px, y + 38 + i * 18, w, 7, 3.5, 0.9); px += w + 9 } deep = Math.max(0, Math.min(3, deep + d.pick([-1, 0, 1, 1]))) } }
  }],
  groceries: ['Groceries', 'shopping supermarket food market store', (d) => {
    soft(d); ground(d); row(d, [['basket', 800, { size: 1.15 }], ['milk', 890], ['apple', 944], ['bread', 712], ['carrot', 1000], ['jar', 1060], ['bottle', 1110], ['bread', 1200], ['apple', 1280], ['apple', 1330, { size: 0.85 }], ['milk', 1390], ['basket', 1490], ['carrot', 628], ['apple', 584], ['bottle', 530], ['milk', 470], ['basket', 370], ['bread', 250], ['carrot', 180], ['jar', 120], ['apple', 50]])
  }],
  coffee: ['Coffee', 'cafe break breakfast tea', (d) => {
    soft(d); ground(d); const machine = (d) => d.rect('near', -50, -104, 100, 24, 5).rect('mid', -50, -84, 34, 78).rect('near', -56, -10, 112, 10, 3).rect('near', 2, -82, 28, 12, 2).rect('pop', -6, -98, 12, 10, 3).dot('glow', 30, -93, 5).at(16, -10, things.mug, { size: 0.62 })
    row(d, [[machine, 800, { size: 1.15 }], ['mug', 910], ['jar', 690], ['mug', 620], ['plant', 1000], ['mug', 1100], ['jar', 1170], [machine, 1290], ['mug', 1400], ['plant', 1490], ['bread', 520], ['mug', 420], [machine, 300], ['jar', 200], ['mug', 130], ['plant', 40]])
  }],
  travel: ['Travel', 'holiday trip airplane suitcase flight vacation', (d) => {
    d.sun(660, 74, 26).cloud('paper', 480, 70, 1.1, 0.75).cloud('paper', 1130, 66, 1.2, 0.75).cloud('paper', 120, 60, 1, 0.75).cloud('paper', 1460, 84, 1, 0.75); hills(d)
    d.line('paper', 'M520 104C610 96 690 84 776 66', 3, 0.7).at(840, 58, things.plane, { turn: -13, size: 1.05 }).at(290, 64, things.plane, { turn: -8, size: 0.6 }).at(1330, 52, things.plane, { turn: -8, size: 0.6 })
    ground(d); row(d, [['suitcase', 800], ['backpack', 886, { size: 0.9 }], ['palm', 1010], ['suitcase', 700, { size: 0.8 }], ['palm', 600, { flip: true }], ['suitcase', 1210], ['backpack', 1300], ['palm', 1430], ['suitcase', 400], ['backpack', 320], ['palm', 160, { flip: true }]])
  }],
  music: ['Music', 'guitar band concert instruments song', (d) => {
    for (const [i, y] of [34, 50, 66, 82, 98].entries()) d.line('far', `M0 ${y}C400 ${y - 34 + i * 4} 800 ${y + 34 - i * 4} 1600 ${y - 10}`, 2.5)
    for (const [x, y, turn] of [[90, 92, 6], [330, 74, -8], [560, 78, 8], [690, 66, -6], [960, 92, 8], [1080, 78, -8], [1260, 82, 6], [1540, 76, -6]]) d.at(x, y, things.note, { turn, size: 0.8 })
    ground(d); row(d, [['guitar', 800, { size: 1.02 }], ['drum', 900], ['speaker', 700], ['speaker', 1010], ['guitar', 1170], ['drum', 1300], ['speaker', 1420], ['guitar', 440], ['speaker', 560], ['drum', 320], ['speaker', 200], ['guitar', 80]])
  }],
  sport: ['Sports', 'ball fitness gym training tennis soccer basketball', (d) => {
    soft(d); ground(d); row(d, [['ball', 800, { size: 1.15 }], ['racket', 880], ['dumbbell', 690], ['hoop', 1010], ['basketball', 950, { size: 0.85 }], ['bike', 560], ['ball', 1120], ['dumbbell', 1230], ['bike', 1380], ['racket', 1500], ['basketball', 450], ['hoop', 330], ['racket', 250], ['dumbbell', 130], ['ball', 40]])
  }],
  bikes: ['Cycling', 'bike bicycle ride commute', (d) => {
    d.sun(900, 56, 24).cloud('paper', 660, 62, 0.9, 0.7).cloud('paper', 1260, 56, 1, 0.7).cloud('paper', 240, 56, 1, 0.7); hills(d)
    for (const x of [90, 640, 710, 1010, 1100, 1500]) d.at(x, 184, things.round(x % 20 ? 'mid' : 'near'), { size: 1.1 })
    ground(d); row(d, [['bike', 820, { size: 1.1 }], ['bike', 320, { size: 1.1 }], ['bike', 490, { size: 1.1 }], ['bike', 1300, { size: 1.1 }]])
  }],
  party: ['Party', 'birthday celebration cake balloons', (d) => {
    for (let i = 0; i < 60; i++) d.at((i * 137.5) % 1600, (i * 61.8) % 150, (d) => d.rect(SHADES[i % 6], -4, -7, 8, 14, 2), { turn: i * 47 })
    for (let x = 0; x < 1600; x += 400) { d.line('near', `M${x} 6Q${x + 200} 62 ${x + 400} 6`, 2.5); for (let i = 1; i < 8; i++) { const t = i / 8; d.at(x + 400 * t, 6 + 112 * t * (1 - t), (d) => d.path(['pop', 'mid', 'glow', 'near'][i % 4], 'M-15 0H15L0 26z'), { turn: (0.5 - t) * 24 }) } }
    ground(d); row(d, [['cake', 800, { size: 1.1 }], ['gift', 900], [things.balloon('pop'), 966], [things.balloon('mid'), 1000, { size: 0.85 }], ['gift', 696, { size: 0.85 }], [things.balloon('mid'), 630], [things.balloon('glow'), 596, { size: 0.8 }], ['gift', 1120], ['cake', 1230], [things.balloon('pop'), 1340], [things.balloon('glow'), 1380, { size: 0.85 }], ['gift', 1470], ['gift', 470], ['cake', 360], [things.balloon('pop'), 250], [things.balloon('mid'), 210, { size: 0.85 }], ['gift', 110]])
  }],
  gifts: ['Gifts', 'presents wishlist christmas birthday', (d) => {
    for (let i = 0; i < 34; i++) d.star(i % 3 ? 'glow' : 'paper', (i * 173) % 1600, (i * 53) % 130, 5 + (i % 4) * 2, 0.9)
    ground(d); let i = 0; for (let x = 44; x < 1600; x += 84, i++) d.at(x, GROUND, things.gift, { size: [1.15, 0.8, 1.3, 0.95][i % 4] })
  }],
  pets: ['Pets', 'cat dog animals vet', (d) => {
    for (let i = 0; i < 26; i++) d.at((i * 211) % 1600, 24 + ((i * 67) % 120), (d) => d.oval('far', 0, 4, 10, 8).dot('far', -11, -7, 4.5).dot('far', -4, -13, 4.5).dot('far', 5, -13, 4.5).dot('far', 12, -7, 4.5), { turn: (i * 40) % 90 - 45 })
    ground(d); row(d, [['dog', 850, { size: 1.1 }], ['cat', 720, { size: 1.05 }], ['bowl', 950], ['bone', 1030], ['cat', 1140, { flip: true }], ['dog', 1290, { flip: true }], ['bowl', 1410], ['cat', 1510], ['bone', 630], ['dog', 520], ['bowl', 410], ['cat', 300], ['bone', 200], ['dog', 90]])
  }],
  kids: ['Toys', 'kids children baby play', (d) => {
    for (const [i, r] of [150, 126, 102].entries()) d.ring(['pop', 'glow', 'mid'][i], 800, 190, r, 20, 0.5)
    d.cloud('paper', 380, 66, 1, 0.75).cloud('paper', 1180, 60, 1.1, 0.75).cloud('paper', 90, 70, 0.9, 0.75).cloud('paper', 1500, 72, 0.9, 0.75)
    ground(d); row(d, [['bear', 800, { size: 1.1 }], ['blocks', 690], ['rocket', 905, { y: 174, size: 0.9 }], ['car', 1030, { size: 0.75 }], ['ball', 1120], ['bear', 1220], ['blocks', 1330], ['rocket', 1440, { y: 174 }], ['ball', 580, { size: 0.9 }], ['car', 470, { size: 0.85 }], ['rocket', 360, { y: 174 }], ['bear', 260], ['blocks', 130]])
  }],
  games: ['Games', 'play dice board video gaming', (d) => {
    for (let x = 0; x < 1600; x += 40) for (let y = 0; y < 200; y += 40) if ((x + y) % 80) d.rect('far', x, y, 40, 40, 0, 0.35)
    ground(d); row(d, [['controller', 800, { size: 1.2 }], [things.dice(5), 900], [things.pawn('pop'), 690, { size: 1.15 }], [things.pawn('near'), 640], [things.dice(3), 955], [things.pawn('glow'), 1040, { size: 1.15 }], ['controller', 1170], [things.dice(6), 1290], [things.pawn('near'), 1360], [things.pawn('pop'), 1410, { size: 1.15 }], [things.dice(1), 1500], [things.dice(4), 560], ['controller', 430], [things.pawn('glow'), 320, { size: 1.15 }], [things.pawn('mid'), 270], [things.dice(2), 190], ['controller', 70]])
  }],
  art: ['Art', 'painting drawing creative design craft hobby', (d) => {
    for (const [shade, x, y, r] of [['pop', 560, 60, 40], ['glow', 1020, 70, 46], ['mid', 230, 70, 44], ['pop', 1340, 60, 42], ['glow', 400, 110, 24], ['mid', 1160, 40, 22]]) d.path(shade, `M${x - r} ${y}c0-${r} ${r * 0.8}-${r * 1.2} ${r * 1.2}-${r * 0.7}s${r * 1.1} ${r * 0.2} ${r * 0.8} ${r}s-${r * 0.5} ${r * 1.1}-${r * 1.1} ${r * 0.7}s-${r * 0.9}-${r * 0.3}-${r * 0.9}-${r}z`, 0.4)
    ground(d); row(d, [['easel', 800, { size: 1.1 }], ['paint', 910], ['pencils', 696], ['paintcan', 1010], ['brush', 620], ['easel', 1160], ['pencils', 1270], ['paint', 1370], ['paintcan', 1490], ['paintcan', 530], ['easel', 400], ['brush', 300], ['paint', 210], ['pencils', 90]])
  }],
  tools: ['Tools', 'diy repair building renovation garage hardware', (d) => {
    for (let x = 20; x < 1600; x += 32) for (let y = 16; y < 180; y += 32) d.dot('far', x, y, 3.5, 0.7)
    ground(d); row(d, [['toolbox', 800, { size: 1.1 }], ['hammer', 900], ['screwdriver', 700], ['paintcan', 970], ['ladder', 1070], ['saw', 590], ['toolbox', 1200], ['screwdriver', 1290], ['hammer', 1340], ['saw', 1460], ['ladder', 470], ['hammer', 390], ['toolbox', 280], ['paintcan', 170], ['screwdriver', 110], ['hammer', 50]])
  }],
  cleaning: ['Cleaning', 'chores laundry household tidy washing', (d) => {
    for (let i = 0; i < 44; i++) { const x = (i * 137.5) % 1600, y = (i * 71) % 150, r = 6 + (i % 5) * 4; d.dot('paper', x, y, r, 0.45).dot('paper', x - r * 0.35, y - r * 0.35, r * 0.22) }
    ground(d); row(d, [['washer', 800, { size: 1.15 }], ['bucket', 905], ['broom', 975], ['spray', 696], ['spray', 640, { size: 0.85 }], ['washer', 1100], ['bucket', 1210], ['spray', 1290], ['broom', 1370], ['washer', 1480], ['broom', 560], ['bucket', 470], ['washer', 350], ['spray', 250], ['bucket', 160], ['broom', 70]])
  }],
  health: ['Health', 'doctor medicine care wellbeing fitness', (d) => {
    for (let i = 0; i < 40; i++) d.at((i * 137.5) % 1600, (i * 61.8) % 150, (d) => d.path('far', 'M-4-13H4V-4H13V4H4V13H-4V4H-13V-4H-4z'), { turn: 0, size: 0.7 + (i % 3) * 0.25 })
    ground(d); row(d, [['heart', 800, { size: 1.5 }], ['kit', 920], ['pills', 690], ['apple', 1010], ['dumbbell', 590], ['heart', 1110], ['pills', 1190], ['kit', 1300], ['apple', 1390], ['heart', 1480], ['apple', 490], ['kit', 390], ['heart', 270], ['pills', 190], ['dumbbell', 80]])
  }],
  money: ['Money', 'finance savings budget bills taxes', (d) => {
    d.path('far', 'M0 200V140H60V120H150V132H240V100H330V112H430V84H520V96H620V66H720V78H820V50H920V62H1020V36H1130V52H1230V28H1330V44H1440V20H1600V200Z', 0.6)
    d.line('mid', 'M0 122L150 104L240 116L430 72L620 54L820 36L1020 26L1230 20L1600 8', 4, 0.6)
    ground(d); row(d, [['piggy', 800, { size: 1.3 }], ['coins', 904], ['calendar', 676], ['clipboard', 1030], ['coins', 1120], ['piggy', 1270], ['calendar', 1390], ['coins', 1470], ['coins', 560], ['clipboard', 480], ['piggy', 360], ['coins', 220], ['calendar', 130]])
  }],
  planning: ['Calendar', 'schedule dates agenda planning event', (d) => {
    for (let x = 0, i = 0; x < 1600; x += 64) for (let y = 4; y < 200; y += 50, i++) { const kind = (i * 7) % 11; d.rect(kind === 0 ? 'pop' : kind === 3 ? 'glow' : 'paper', x + 3, y + 3, 58, 44, 6, kind === 0 || kind === 3 ? 0.9 : 0.6); d.rect(kind === 0 ? 'paper' : 'mid', x + 10, y + 10, 11, 8, 2, 0.8); if (kind % 3 === 1) d.rect('mid', x + 10, y + 27, 42, 6, 3, 0.7); if (kind % 4 === 2) d.rect('pop', x + 10, y + 36, 28, 6, 3, 0.8) }
    d.ring('near', 800, 79, 34, 5)
  }],
}

const PATTERNS = {
  confetti: ['Confetti', 'pattern party fun', (d) => scatter(d, 54, (d, i) => { const shade = SHADES[(i * 5) % 6]; [() => d.dot(shade, 0, 0, 7), () => d.path(shade, 'M0-10L10 7H-10Z'), () => d.rect(shade, -5, -10, 10, 20, 2), () => d.line(shade, 'M-16 0q5-11 11 0t11 0 11 0', 4.5), () => d.ring(shade, 0, 0, 7, 4)][(i * 3) % 5]() })],
  dots: ['Dots', 'pattern polka simple calm', (d) => { for (let y = 10, odd = 0; y < 210; y += 30, odd++) for (let x = odd % 2 ? 20 : 0, i = odd; x < 1620; x += 40, i++) d.dot((i * 7 + odd * 3) % 11 === 0 ? 'pop' : (i + odd) % 5 === 0 ? 'mid' : 'far', x, y, 7.5) }],
  bubbles: ['Bubbles', 'pattern circles soft calm', (d) => { for (let i = 0; i < 64; i++) d.dot(['mid', 'far', 'pop', 'paper', 'far'][i % 5], (i * 137.5) % 1640 - 10, (i * 83.7) % 210, 14 + ((i * 29) % 44), 0.34) }],
  rings: ['Rings', 'pattern circles retro', (d) => { for (let x = 0, i = 0; x <= 1600; x += 100) for (let y = i % 2 ? 50 : 0; y <= 200; y += 100, i++) for (const [j, r] of [46, 33, 20, 7].entries()) d.dot(['mid', 'sky', (i * 3) % 4 ? 'far' : 'pop', 'near'][j], x + ((Math.round(y / 50) % 2) * 50), y, r) }],
  scales: ['Scales', 'pattern waves japanese sea', (d) => { for (let y = 20, odd = 0; y < 270; y += 27, odd++) for (let x = odd % 2 ? 54 : 0, i = odd * 2; x < 1660; x += 108, i++) for (const [j, r] of [54, 42, 30, 17].entries()) d.dot(j === 3 && (i * 5 + odd) % 7 === 0 ? 'pop' : ['mid', 'sky', 'far', 'paper'][j], x, y, r) }],
  stripes: ['Stripes', 'pattern diagonal lines simple', (d) => { for (let x = -220, i = 0; x < 1620; x += 44, i++) d.path(['far', 'paper', 'mid', 'far', 'pop', 'far'][i % 6], `M${x} 200L${x + 200} 0H${x + 226}L${x + 26} 200Z`, i % 6 === 1 ? 0.7 : 0.85) }],
  zigzag: ['Zigzag', 'pattern chevron lines retro', (d) => { for (let y = -10, i = 0; y < 230; y += 30, i++) d.line(['mid', 'far', 'pop', 'far', 'near', 'far'][i % 6], `M-20 ${y}${'l25-24l25 24'.repeat(33)}`, 10) }],
  triangles: ['Triangles', 'pattern geometric modern', (d) => { for (let x = -50, i = 0; x < 1650; x += 50, i++) for (let y = 0, j = 0; y < 200; y += 50, j++) { const up = (i + j) % 2, shade = d.pick(['far', 'far', 'sky', 'mid', 'mid', 'near', 'pop', 'glow', 'paper']); d.path(shade, up ? `M${x} ${y + 50}L${x + 50} ${y}L${x + 100} ${y + 50}Z` : `M${x} ${y}H${x + 100}L${x + 50} ${y + 50}Z`, 0.85) } }],
  hexagons: ['Honeycomb', 'pattern hexagons bees geometric', (d) => { for (let j = 0, y = 0; y < 240; y += 45, j++) for (let x = j % 2 ? 26 : 0; x < 1640; x += 52) { const shade = d.pick(['far', 'far', 'far', 'mid', 'glow', 'pop', 'paper']); d.path(shade, `M${x} ${y - 27}l23.500 13.500v27l-23.500 13.500l-23.500-13.500v-27z`, 0.9) } }],
  tiles: ['Tiles', 'pattern arches bathroom geometric', (d) => { for (let x = 0, i = 0; x < 1600; x += 50) for (let y = 0; y < 200; y += 50, i++) { const shade = d.pick(['mid', 'near', 'far', 'pop', 'mid', 'glow']), turn = Math.floor(d.random() * 4) * 90; d.at(x + 25, y + 25, (d) => d.path(shade, 'M-25-25A50 50 0 0 1 25 25H-25Z').path('sky', 'M-25-1A26 26 0 0 1 1 25H-25Z'), { turn }) } }],
  mosaic: ['Mosaic', 'pattern squares blocks pixels', (d) => { for (let x = 0; x < 1600; x += 40) for (let y = 0; y < 200; y += 40) d.rect(d.pick(['far', 'far', 'mid', 'mid', 'sky', 'near', 'pop', 'glow', 'paper']), x + 2, y + 2, 36, 36, 5, 0.9) }],
  terrazzo: ['Terrazzo', 'pattern stone modern', (d) => scatter(d, 50, (d, i) => { const r = d.between(9, 21), n = 5 + (i % 2); let path = ''; for (let j = 0; j < n; j++) { const a = (j / n) * Math.PI * 2, far = r * d.between(0.7, 1.1); path += `${j ? 'L' : 'M'}${(Math.cos(a) * far).toFixed(1)} ${(Math.sin(a) * far * 0.75).toFixed(1)}` } d.path(SHADES[(i * 7) % 6], path + 'Z', 0.9) })],
  squiggles: ['Squiggles', 'pattern memphis nineties fun', (d) => scatter(d, 92, (d, i) => { const shade = ['near', 'pop', 'mid', 'glow'][i % 4]; [() => d.line(shade, 'M-30 0q7.500-18 15 0t15 0 15 0 15 0', 7), () => d.ring(shade, 0, 0, 15, 7), () => d.line(shade, 'M-14 0H14M0-14V14', 7), () => { for (const x of [-16, 0, 16]) for (const y of [-8, 8]) d.dot(shade, x, y, 4) }, () => d.path(shade, 'M-22 10A22 22 0 0 1 22 10Z')][(i * 3) % 5]() })],
  leaves: ['Leaves', 'pattern plants nature botanical jungle', (d) => { scatter(d, 78, (d, i) => d.path(['far', 'mid', 'mid', 'pop'][i % 4], 'M0 40C-24 18-22-18 0-40C22-18 24 18 0 40z', 0.9).line(i % 4 === 0 ? 'mid' : 'sky', 'M0 44V-26M0 20L-11 8M0 20L11 8M0 4L-11-8M0 4L11-8', 2.5)) }],
  rays: ['Rays', 'pattern sunburst sun retro', (d) => { for (let i = 0; i < 48; i += 2) { const a = Math.PI + (i * Math.PI) / 48, b = a + Math.PI / 48; d.path(i % 12 === 0 ? 'pop' : i % 4 ? 'far' : 'mid', `M800 210L${(800 + Math.cos(a) * 1000).toFixed(1)} ${(210 + Math.sin(a) * 1000).toFixed(1)}L${(800 + Math.cos(b) * 1000).toFixed(1)} ${(210 + Math.sin(b) * 1000).toFixed(1)}Z`, 0.7) } d.dot('glow', 800, 210, 84).dot('paper', 800, 210, 58, 0.6) }],
  contours: ['Contours', 'pattern map lines topographic calm', (d) => { const y = (x, i) => i * 17 - 40 + 30 * Math.sin(x / 190 + i * 0.13) + 17 * Math.sin(x / 83 - i * 0.21); for (let i = 0; i < 17; i++) { let path = `M0 ${y(0, i).toFixed(1)}`; for (let x = 40; x <= 1600; x += 40) path += `Q${x - 20} ${(2 * y(x - 20, i) - (y(x - 40, i) + y(x, i)) / 2).toFixed(1)} ${x} ${y(x, i).toFixed(1)}`; d.line(i % 5 === 2 ? 'pop' : 'mid', path, i % 5 === 2 ? 3.5 : 2.5, 0.75) } }],
  ribbons: ['Ribbons', 'pattern waves flowing soft abstract', (d) => { const shades = ['far', 'mid', 'glow', 'pop', 'near']; for (const [i, shade] of shades.entries()) { const y = 46 + i * 32; d.path(shade, `M0 ${y}C260 ${y - 70 + i * 8} 480 ${y + 64} 800 ${y}S1330 ${y - 62} 1600 ${y + 10}V200H0Z`, 0.9) } }],
  plaid: ['Plaid', 'pattern tartan picnic cloth', (d) => { for (let x = 0; x < 1600; x += 80) d.rect('mid', x, 0, 32, 200, 0, 0.4).rect('pop', x + 54, 0, 5, 200, 0, 0.7); for (let y = 0; y < 200; y += 80) d.rect('mid', 0, y, 1600, 32, 0, 0.4).rect('pop', 0, y + 54, 1600, 5, 0, 0.7) }],
}

const groups = { Places: SCENES, Themes: THEMES, Patterns: PATTERNS }
const headers = []
for (const [group, drawings] of Object.entries(groups)) for (const [name, [title, words, draw]] of Object.entries(drawings)) {
  const drawing = new Drawing()
  draw(drawing)
  // Full opacity and no line are usual.
  headers.push({ name, title, group, words, shapes: drawing.shapes.map(([shade, path, opacity, width]) => (width ? [shade, path, opacity, width] : opacity < 1 ? [shade, path, opacity] : [shade, path])) })
}

const root = new URL('../../web/src/', import.meta.url)
const list = headers.map(({ shapes, ...about }) => about)
writeFileSync(new URL('lib/header-names.json', root), `[\n${list.map((each) => '  ' + JSON.stringify(each)).join(',\n')}\n]\n`)
// One file for each, as a page shows one at a time. The Android app includes them too.
rmSync(new URL('headers', root), { recursive: true, force: true })
mkdirSync(new URL('headers', root))
let size = 0
for (const { name, shapes } of headers) {
  const art = `[\n${shapes.map((shape) => JSON.stringify(shape)).join(',\n')}\n]\n`
  size += art.length
  writeFileSync(new URL(`headers/${name}.json`, root), art)
}
const quoted = (text) => JSON.stringify(text)
writeFileSync(new URL('../../android/app/src/main/kotlin/com/timvisee/wobbo/core/Headers.kt', root), `// Made by design/headers/make.mjs, along with the drawings.

package com.timvisee.wobbo.core

class Header(val name: String, val title: String, val group: String, private val words: String) {
    private val all by lazy { "$title $group $words".lowercase().split(' ', '-') }

    /** Whether every word is in its name or what it is about. */
    fun fits(text: String) = fold(text).split(' ').filter { it.isNotEmpty() }.all { part -> all.any { it.startsWith(part) } }
}

val HEADERS = listOf(
${list.map(({ name, title, group, words }) => `    Header(${[name, title, group, words].map(quoted).join(', ')}),`).join('\n')}
).associateBy { it.name }
`)
console.log(`${headers.length} drawings, ${Math.round(size / 1024)} kB`)
