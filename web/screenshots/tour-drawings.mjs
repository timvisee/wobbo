// The house and the rooms of the tour, for tour-page.mjs.
import { readFileSync } from 'node:fs'

const rect = (x, y, w, h, fill, r = 0, more = '') => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${fill}"${r ? ` rx="${r}"` : ''}${more && ` ${more}`}/>`
const circle = (x, y, r, fill, more = '') => `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}"${more && ` ${more}`}/>`
const path = (d, fill, more = '') => `<path d="${d}" fill="${fill}"${more && ` ${more}`}/>`
const line = (d, stroke, width, more = '') => `<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"${more && ` ${more}`}/>`
const group = (kind, inside) => `<g class="${kind}">${inside}</g>`
const WOOD = '#8a4b33', WOOD_LOW = '#713a27', OAK = '#c98250', INK = '#3a1420', CORAL = '#ff8b76', RED = '#e0533f'
const TEAL = '#1f6f73', GREEN = '#5f9d80', BLUE = '#5b8fc7', SUN = '#ffc94d', CREAM = '#fff8f0', STEEL = '#8b98a0', STEEL_LOW = '#54616a'

/** From the design of the mascot, on the floor at y. What is `behind` or in `front` is in its size of 120 by 120, so
 * that it's worn or held: the top of the head is at 22, the hands are at the end of the `arms`. `body` gives a friend
 * another color. */
function wobbo(mood, x, y, size, { body, arms, swing, wink, behind = '', front = '' } = {}) {
  const scale = size / 120
  let inside = readFileSync(new URL(`../../design/mascot/${mood}.svg`, import.meta.url), 'utf8').replace(/^[^>]*>\s*<ellipse[^>]*>/, '').replace('</svg>', '').replaceAll('\n', '')
  if (arms) inside = inside.replace(/(<g stroke="#EC6250" stroke-width="8">).*?<\/g>/, `$1${arms.map((d, i) => `<path${swing && i ? ` class="${swing}"` : ''} d="${d}"/>`).join('')}</g>`)
  if (wink) inside = inside.replace('<circle cx="46" cy="56"', `<circle class="${wink}" cx="46" cy="56"`)
  if (body) inside = inside.replaceAll('#FF7E67', body[0]).replaceAll('#EC6250', body[1]).replaceAll('#F4543F', body[1])
  return `<g transform="translate(${+(x - size / 2).toFixed(2)} ${+(y - 105 * scale).toFixed(2)}) scale(${+scale.toFixed(4)})" fill="none" stroke-linecap="round" stroke-linejoin="round"><g class="breath">${behind}${inside}${front}</g></g>`
}
/** Flat, like those of the stack. It lies in the pan, and the other side is done a bit more. */
const PANCAKE = rect(127.5, 38.4, 31, 5.4, '#f7d08a', 2.7) + rect(128.5, 38.2, 29, 2.5, '#dd9440', 1.25) + rect(128.5, 41.6, 29, 2.4, '#b8702c', 1.2)
const words = (x, y, size, text, fill = WOOD_LOW) => `<text x="${x}" y="${y}" font-size="${size}" fill="${fill}" text-anchor="middle">${text}</text>`
const clip = (id, shape, inside) => `<clipPath id="${id}">${shape}</clipPath><g clip-path="url(#${id})">${inside}</g>`
/** On its feet at 0, 0, on its way to the right. */
const bug = (which, fill, spots) => group(`bug ${which}`, group('hop', line('M-4-2l-1.5 2M0-2v2M4-2l1.5 2M8.5-5.5l2.5-2.5M7-6l1-3', '#2a0e17', 1.3) + circle(7, -4, 2.9, '#2a0e17') + path('M-7.5-1.5Q-7.5-9.5 0-9.5T7-1.5Z', fill) + circle(-3.5, -4.5, 1.4, spots) + circle(1, -6.5, 1.3, spots) + circle(3, -3.3, 1.2, spots)))
const shade = (x, y, rx) => `<ellipse cx="${x}" cy="${y}" rx="${rx}" ry="5" fill="#000" opacity=".12"/>`
const plant = (x, y, s = 1) => `<g transform="translate(${x} ${y}) scale(${s})">${group('sway', path('M0-36Q-34-50-38-88Q-6-82 0-36Q-2-78 14-106Q32-74 0-36Q12-66 42-70Q36-38 0-36Z', GREEN))}${path('M-20-38H20L14 0H-14Z', '#d9694f')}${rect(-23, -42, 46, 9, '#c4563d', 2)}</g>`

/** What is in each room of the house, in 100 by 90. */
const SMALL = {
  wardrobe: rect(4, 22, 104, 5, WOOD) + [[CORAL, 31], [BLUE, 81]].map(([fill, x]) => path(`M${x - 7} 29q7 4 14 0l11 5 8 17-9 4v24q-17 4-34 0V55l-9-4 8-17z`, fill)).join('') + rect(4, 22, 4, 68, WOOD) + rect(106, 22, 4, 68, WOOD),
  window: `<path class="view" d="M14 14h82v60H14z"/><circle class="orb" cx="74" cy="33" r="10"/>${path('M14 62q24-14 42-4t40-5v21H14z', GREEN)}${line('M14 14h82v60H14zM55 14v60', WOOD, 5)}${path('M6 10h20q2 40-14 74H6zM104 10H84q-2 40 14 74h6z', CORAL)}`,
  desk: rect(4, 50, 110, 7, WOOD) + rect(12, 57, 7, 33, WOOD) + rect(98, 57, 7, 33, WOOD) + path('m52 50 7-24h32l-7 24z', CREAM) + line('m63 33h20M61 41h14', INK, 2) + line('M28 49V26l15-13', INK, 4) + path('m35 5 21 12-15 15z', CORAL),
  living: rect(34, 4, 48, 30, INK, 2) + rect(38, 8, 40, 22, '#a5d3e8') + path('M10 52q0-10 10-10h76q10 0 10 10v22H10z', TEAL) + path('M0 62q10-6 17 3v11h82V65q7-9 17-3v24H0z', '#2c8b8f') + rect(19, 62, 38, 14, '#3a9a9e', 3) + rect(59, 62, 38, 14, '#3a9a9e', 3),
  door: rect(8, 6, 56, 84, WOOD, 2) + rect(14, 12, 44, 78, '#a5d3e8') + path('M14 70q24-9 44-2v22H14z', GREEN) + path('M14 12 34 18v66l-20 6z', RED) + circle(30, 52, 2.2, SUN) + rect(74, 52, 40, 38, '#d8a06a') + rect(74, 52, 40, 6, '#c08551') + rect(81, 26, 27, 26, '#e0b07e') + rect(81, 26, 27, 5, '#c08551'),
  workshop: rect(4, 54, 112, 8, WOOD) + rect(12, 62, 8, 28, WOOD) + rect(98, 62, 8, 28, WOOD) + rect(36, 40, 34, 14, BLUE) + rect(74, 30, 24, 24, SUN) + line('M18 12v30', OAK, 5) + rect(7, 8, 22, 10, STEEL_LOW, 2) + line('M58 10v20', RED, 7) + line('M58 24v11', STEEL, 3),
  kitchen: rect(6, 4, 36, 86, TEAL, 4) + rect(6, 32, 36, 3, '#185a5d') + line('M36 14v11M36 42v14', CREAM, 3) + rect(13, 11, 13, 13, SUN, 1) + rect(46, 52, 72, 38, '#e0b07e') + rect(46, 48, 72, 7, WOOD) + rect(51, 61, 29, 23, OAK, 2) + rect(84, 61, 29, 23, OAK, 2) + rect(66, 31, 34, 17, RED, 3) + rect(62, 28, 42, 5, INK, 2) + circle(83, 26, 3, INK),
  cellar: rect(8, 6, 46, 78, '#2b3540', 4) + [14, 31, 48, 65].map((y, i) => rect(13, y, 36, 12, '#465463', 2) + circle(20, y + 6, 2.2, i === 2 ? SUN : '#6fd3a4', 'class="blink"') + line(`M29 ${y + 6}h14`, '#8b98a0', 2)).join('') + rect(60, 72, 62, 5, WOOD) + [[64, 54], [83, 54], [102, 54]].map(([x, y], i) => rect(x, y + 3, 15, 15, [CORAL, SUN, GREEN, BLUE, CORAL, SUN][i], 3) + rect(x + 2, y, 11, 4, CREAM)).join(''),
}
const ROWS = [['wardrobe', 62, 184], ['window', 304, 184], ['desk', 62, 284], ['living', 304, 284], ['door', 62, 384], ['kitchen', 304, 384]]
const NAMES = { attic: 'Attic', wardrobe: 'Wardrobe', window: 'Window', desk: 'Desk', living: 'Living room', door: 'Front door', kitchen: 'Kitchen', workshop: 'Workshop', cellar: 'Cellar' }

/** With the names on top of the page, and without for the map. */
export function house(rooms, { map = false, far = false } = {}) {
  const title = (id) => rooms.find((room) => room.id === id).name
  const room = (id, shape, x, y, inside, label, spot) => far ? `<g>${shape}<g transform="translate(${x} ${y})">${inside}</g></g>` : `<a href="#${id}" data-room="${id}" data-spot="${spot.join(' ')}"${map ? ` aria-label="${title(id)}"` : ''}><title>${title(id)}</title>${shape}<g class="things"><g transform="translate(${x} ${y})">${inside}</g></g>${map ? '' : `<text x="${label[0]}" y="${label[1]}">${NAMES[id]}</text>`}</a>`
  return `<svg class="house${map ? ' small' : ''}" ${far ? 'x="1035" y="447" width="270" height="270" ' : ''}viewBox="0 0 600 600"${far ? '' : ' role="group" aria-label="The rooms"'}>
${far ? '' : '<path class="earth" d="M20 482H580a20 20 0 0 1 20 20Q580 600 300 600T0 502a20 20 0 0 1 20-20Z"/>'}
<g class="smoke"><circle cx="463" cy="34" r="9"/><circle cx="463" cy="34" r="12"/><circle cx="463" cy="34" r="10"/></g>
<path class="chimney" d="M442 48h42v74h-42z"/>${far ? '' : '<path class="wall under" d="M84 478h432v108H84z"/>'}<path class="wall" d="M50 168h500v316H50z"/>
<path class="roof" d="M300 4 592 166a9 9 0 0 1-5 17H13a9 9 0 0 1-5-17Z"/>
${room('attic', '<path class="room" d="M300 42 492 150a8 8 0 0 1-4 15H112a8 8 0 0 1-4-15Z"/>', 0, 0, rect(196, 126, 62, 38, OAK) + rect(191, 112, 72, 17, WOOD, 4) + rect(222, 122, 10, 11, SUN) + path('M352 104h34v13a17 17 0 0 1-34 0zM365 132h8v16h-8zM356 148h26v16h-26z', '#f0b53c') + rect(394, 136, 34, 28, '#e0b07e'), [304, 92], [300, 164])}
${ROWS.map(([id, x, y]) => room(id, `<rect class="room" x="${x}" y="${y}" width="234" height="92" rx="6"/>`, x + 8, y + 2, SMALL[id], [x + 178, y + 29], [x + 178, y + 91])).join('\n')}
${far ? '' : [['workshop', 96], ['cellar', 304]].map(([id, x]) => room(id, `<rect class="room under" x="${x}" y="488" width="200" height="92" rx="6"/>`, x + 6, 488, SMALL[id], [x + 154, 513], [x + 154, 577])).join('\n')}
<g class="dweller" aria-hidden="true">${far ? '' : wobbo('calm', 0, 0, 58)}</g>
</svg>`
}

const books = (x, y, list) => { let at = x; return list.map(([w, h, fill]) => { const book = rect(at, y - h, w, h, fill, 1.5) + rect(at, y - h + 7, w, 4, '#ffffff59'); at += w + 2; return book }).join('') }
const box = (x, y, w, h, tape = true) => rect(x, y - h, w, h, '#d8a06a', 2) + rect(x, y - h, w, 10, '#c08551', 2) + (tape ? rect(x + w / 2 - 7, y - h, 14, h * 0.42, '#f0cf9f') : '')
const light = (id, from, to, d) => `<linearGradient id="${id}" x1="0" y1="${from}" x2="0" y2="${to}" gradientUnits="userSpaceOnUse"><stop class="lit" offset="0"/><stop class="unlit" offset="1"/></linearGradient>${path(d, `url(#${id})`)}`

/** On the left of a window, held together by a band. */
const CURTAIN = path('M46 24H114Q112 126 74 172V184Q90 208 94 246H40Q48 210 46 184Z', CORAL) + line('M68 32Q68 124 57 168M91 32Q88 120 66 168M57 190Q56 216 53 238M66 190Q74 212 77 238', '#e9705b', 4) + rect(41, 169, 38, 13, SUN, 6)

/** The front door, which is open to the outside: its right side is further away. From 0 to 1 over its width and height. */
const LEAF = (() => {
  const at = (u, v) => { const top = 34 + 16 * u; return `${+(66 + 60 * u).toFixed(1)} ${+(top + (300 - 17 * u - top) * v).toFixed(1)}` }
  const part = (u, v, u2, v2, fill, more) => path(`M${at(u, v)}L${at(u2, v)}L${at(u2, v2)}L${at(u, v2)}z`, fill, more)
  const panel = (v, v2) => part(0.16, v, 0.84, v2, '#b93c2a') + part(0.22, v + 0.014, 0.84, v2, '#ee6b55') + part(0.22, v + 0.014, 0.78, v2 - 0.014, '#d2492f')
  return part(0, 0, 1, 1, RED) + part(0.16, 0.07, 0.84, 0.36, '#b93c2a') + part(0.22, 0.085, 0.78, 0.345, '', 'class="view"').replace('fill="" ', '') + part(0.47, 0.085, 0.53, 0.345, RED) + part(0.22, 0.205, 0.78, 0.222, RED) + panel(0.6, 0.76) + panel(0.8, 0.95)
    + part(0.24, 0.45, 0.66, 0.5, '#e0a32c') + part(0.29, 0.468, 0.61, 0.482, '#8f5a14')
    + [0.12, 0.5, 0.88].map((v) => part(0, v - 0.025, 0.06, v + 0.025, '#e0a32c')).join('')
    + part(0.76, 0.43, 0.92, 0.58, '#e0a32c') + path('M116 174.5a1.7 2.6 0 1 1 1.8 0l.8 4h-3.4z', '#8f5a14')
    // The knob sticks out of the door, so it's seen from aside.
    + '<ellipse cx="117" cy="162" rx="3.4" ry="7" fill="#b9781a"/>' + path('M117 159.2h8v5.6h-8z', '#c98220') + path('M123 158q1-4.5 5-5.5 8.5-.5 8.5 9.5t-8.5 9.5q-4-1-5-5.5z', '#e0a32c') + '<ellipse cx="131" cy="162" rx="5" ry="8.2" fill="#ffc94d"/><ellipse cx="131.5" cy="158.5" rx="1.7" ry="2.6" fill="#fff3d6"/>'
})()

/** Clothes for someone round, on a hanger that hangs at the top. */
const SHIRT = 'M-11 15Q0 24 11 15L36 23Q49 32 55 58L39 65 36 55Q41 92 37 118Q0 127-37 118Q-41 92-36 55L-39 65-55 58Q-49 32-36 23Z'
const shirt = (id, x, y, fill, low, more) => `<g transform="translate(${x} ${y}) scale(1.14)">${line('M0 0v-5a5 5 0 1 0-5-5M-24 20 0 3l24 17', STEEL, 3)}${path(SHIRT, fill)}${clip(id, path(SHIRT, fill), more + path('M-60 108Q0 120 60 108V130H-60Z', low))}</g>`

const HAT = `<g class="tip"><g transform="rotate(6 60 28)">${path('M39-13Q60-19 81-13L78 29H42Z', INK)}${path('M40.6 8Q60 14 79.4 8L78.2 24Q60 31 41.8 24Z', TEAL)}<ellipse cx="60" cy="28" rx="37" ry="7.5" fill="${INK}"/></g></g>`
const BOW = path('M60 95 43 87q-4 8 0 17zM60 95l17-8q4 8 0 17z', TEAL) + rect(55, 90, 10, 11, '#185a5d', 3)
const DRESSED = { front: BOW + HAT }
const trophy = (x, y, s) => `<g transform="translate(${x} ${y}) scale(${s})">${line('M-24-66h-11q0 24 20 25M24-66h11q0 24-20 25', '#e0a32c', 6)}${path('M-26-76h52v24a26 26 0 0 1-52 0zM-7-30H7v18H-7z', '#f0b53c')}${rect(-20, -14, 40, 14, '#c98220', 2)}${line('m-9-56 7 7 12-14', INK, 5)}</g>`

/** Next to the title of a room. The floor is at 300. */
export const SCENES = {
  window: rect(70, 34, 290, 206, WOOD, 6) + clip('glass', rect(84, 48, 262, 178, '#fff'), `<path class="view" d="M84 48h262v178H84z"/><g class="night"><circle cx="128" cy="76" r="2"/><circle cx="168" cy="66" r="2.4"/><circle cx="240" cy="84" r="1.8"/><circle cx="200" cy="112" r="2"/><circle cx="318" cy="146" r="2"/></g><circle class="halo" cx="300" cy="88" r="36"/><circle class="orb" cx="300" cy="88" r="23"/>`
      + `<g class="drift"><path class="cloud" d="M116 118h62a13 13 0 0 0-3-25 20 20 0 0 0-37-7 16 16 0 0 0-22 32Z"/></g>`
      // The hill goes over the bottom of the house, so that it stands on it.
      + rect(240, 146, 38, 40, CREAM) + path('m232 148 27-23 27 23z', CORAL) + rect(253, 158, 12, 30, WOOD) + path('M84 208C140 192 200 176 259 176S324 188 346 194V226H84z', GREEN)
      + path('M253 176h12q3 14 13 20t2 24h-34q14-12 6-22t1-22z', '#f0d9b5') + path('M84 216Q150 198 214 211T346 212V226H84z', '#427d64'))
    + rect(208, 48, 13, 178, WOOD) + rect(84, 126, 262, 9, WOOD) + rect(54, 236, 322, 14, WOOD_LOW, 4)
    + line('M40 24H390', INK, 7) + circle(40, 24, 7, INK) + circle(390, 24, 7, INK) + group('curtain', CURTAIN) + `<g transform="translate(430 0) scale(-1 1)">${group('curtain', CURTAIN)}</g>`
    + shade(424, 300, 52) + shade(570, 300, 22) + group('sway', line('M576 272V246', '#427d64', 4) + path('M576 252q-20 0-22-17q20-1 22 17zM576 249q1-21 23-20q0 19-23 20z', GREEN)) + path('M548 272h44l-5 28h-34z', '#d9694f') + rect(544, 268, 52, 9, '#c4563d', 2)
    + wobbo('hello', 424, 300, 156, { arms: ['M27 70q-11 4-13 14', 'M93 68q30-1 38-33'],
      front: `<g transform="translate(116 33) rotate(40)">${line('M24 17 44-3', '#4674a8', 5)}${path('M39-9 51 3l3-4-12-12z', '#4674a8')}${line('M4 1q9-19 18 0M1 5q-15 3 0 15', '#4674a8', 4)}${path('M0 0h26l2 25H-2z', BLUE)}${rect(-1, 6, 28, 4, '#7fabdb')}</g>` + group('water', line('M158 57q9 3 9 23M156 61q5 4 5 19M160 54q13 3 14 26', '#7db8e8', 2.6)) }),
  desk: rect(40, 74, 168, 9, WOOD) + path('M56 83h8v12zM184 83h8v12z', WOOD_LOW) + books(50, 74, [[14, 44, CORAL], [11, 52, TEAL], [16, 40, SUN], [12, 48, BLUE], [14, 42, GREEN], [10, 50, RED]]) + circle(174, 55, 19, INK) + circle(174, 55, 15, CREAM) + line('M174 55V46M174 55l6 4', INK, 3)
    + line('M452 262v28M422 296q0-10 30-10t30 10', STEEL_LOW, 7) + circle(422, 295, 5, INK) + circle(482, 295, 5, INK) + path('M388 206v-50q0-26 26-26h76q26 0 26 26v50z', TEAL) + line('M400 196v-36q0-18 18-18h68q18 0 18 18v36', '#3a9a9e', 4)
    + clip('above', rect(300, 20, 300, 186, '#fff'), wobbo('calm', 452, 222, 178, { arms: ['M93 70q12 8 14 26'] }))
    + rect(96, 206, 470, 16, WOOD, 4) + rect(122, 222, 15, 78, WOOD_LOW) + rect(526, 222, 15, 78, WOOD_LOW) + rect(398, 222, 128, 46, WOOD_LOW) + rect(404, 228, 116, 34, '#82452f', 3) + circle(462, 245, 5, SUN)
    + path('M164 206q0-10 10-10h44q10 0 10 10z', INK) + line('M196 196v-62l50-42', INK, 7) + circle(196, 134, 7, INK)
    + clip('beam', rect(150, 20, 300, 186, '#fff'), `<g transform="translate(248 88) rotate(-27)">${light('lamp', 30, 150, 'M-29 30H29L76 170H-76Z')}</g>`) + `<g transform="translate(248 88) rotate(-27)"><ellipse cx="0" cy="30" rx="23" ry="9" fill="${SUN}"/>${path('M-13-4Q-29 8-31 30H31Q29 8 13-4z', CORAL)}${rect(-10, -14, 20, 13, INK, 4)}</g>`
    + path('m262 206 12-46h86l-12 46z', CREAM) + line('m284 172h60M281 182h46M278 192h28', '#c9a79d', 4)
    + line('M322 190l24-34', SUN, 6) + line('M322 190l3-4', INK, 5) + line('M401 166Q372 170 349 176', '#EC6250', 11.8)
    + rect(526, 178, 28, 28, TEAL, 4) + line('M555 185h7v13h-7', TEAL, 5) + group('steam', line('M535 170q-6-9 0-17t0-17M546 170q-6-9 0-17t0-17', '#b9a7a4', 3.5))
    + circle(66, 260, 11, CREAM) + circle(83, 258, 12, '#f3ded4') + path('M50 264h48l-7 36H57z', STEEL) + line('M58 274h32', STEEL_LOW, 3) + circle(32, 292, 8, CREAM),
  workshop: rect(50, 20, 320, 142, '#e0b07e', 6) + [74, 114, 154, 194, 234, 274, 314, 350].flatMap((x) => [40, 70, 100, 140].map((y) => circle(x, y, 2.2, '#b98556'))).join('')
    + line('M100 56v76', OAK, 10) + path('M76 40q0-5 5-5h34q11 2 12 16l-15-2v11H92V49l-16 2z', STEEL_LOW) + `<g transform="translate(222 90) rotate(5)">${path(`M-32-44 66-24V-7${'l-3.5 7l-3.5-7'.repeat(14)}z`, STEEL)}${path('M-62-48H-28V-2H-50C-62-2-68-10-62-20C-58-28-58-34-64-40C-68-44-66-48-62-48z', RED)}${rect(-51, -37, 12, 24, '#e0b07e', 5)}${circle(-33, -40, 2.2, CREAM) + circle(-33, -10, 2.2, CREAM)}</g>`
    // The opening fits a bolt with six sides, and so does the ring.
    + line('M334 62v66', STEEL, 11) + circle(334, 52, 20, STEEL) + path('M325 28v25l9 5.5 9-5.5V28z', '#e0b07e') + circle(334, 134, 12, STEEL) + path('m334 127 6 3.5v7l-6 3.5-6-3.5v-7z', '#e0b07e')
    + rect(30, 212, 384, 18, WOOD, 4) + rect(56, 230, 18, 70, WOOD_LOW) + rect(370, 230, 18, 70, WOOD_LOW) + rect(74, 266, 296, 10, WOOD_LOW) + box(104, 266, 54, 28) + rect(200, 240, 76, 26, BLUE, 3) + rect(200, 249, 76, 4, '#4674a8') + rect(228, 234, 20, 8, STEEL_LOW, 3)
    + rect(206, 148, 80, 64, SUN) + path('M206 148h80v9h-80z', '#e5ae33') + path('M190 152 246 104l56 48z', CORAL) + line('M190 152 246 104l56 48', RED, 6) + circle(246, 177, 13, INK) + clip('nest', circle(246, 177, 13, '#fff'), group('peek', group('turn', path('M234 196V181a11 11 0 0 1 22 0v15z', BLUE) + path('M252 177l8 3.5-8 3z', SUN) + circle(248.5, 177, 3.4, '#fff') + circle(249.5, 177, 1.7, '#2a0e17')))) + group('startled', line('M231 168l-6-4M237.5 162l-3.5-6M254.5 162l3.5-6M261 168l6-4', '#fff', 3.2)) + line('M246 199h1', INK, 7) + rect(58, 196, 120, 16, OAK, 2) + rect(74, 182, 92, 14, '#dba070', 2) + line('M70 204h40M88 189h30', '#b06f44', 2) + rect(326, 182, 52, 30, RED, 4) + rect(326, 192, 52, 4, '#b93c2a') + line('M340 182v-9h24v9', INK, 4)
    + shade(496, 300, 58) + wobbo('happy', 496, 300, 168, { behind: `<g transform="rotate(24 107 38)">${line('M107 50V6', OAK, 7)}${path('M93-6q0-4 4-4h20q9 1 11 11l-13-1v9H99V0z', STEEL_LOW)}</g>` }),
  living: rect(216, 12, 172, 100, INK, 8) + rect(226, 22, 152, 80, CREAM, 3) + [[236, CORAL], [272, GREEN], [308, '#8a5cc2'], [344, STEEL]].map(([x, fill], i) => rect(x, 32, 28, 5, fill, 2) + [44, 56, 68, 80].slice(0, 4 - i).map((y) => circle(x + 4, y + 2, 2.6, 'none', 'stroke="#54616a" stroke-width="1.6"') + rect(x + 10, y, 17, 4, '#c9b4ad', 2)).join('')).join('')
    + line('M70 294V112', INK, 7) + path('M40 300q0-9 14-9h32q14 0 14 9z', INK) + light('floor-lamp', 122, 270, 'M34 124 2 270H138L106 124Z') + path('M50 70h40l20 56H30z', SUN) + path('M34 115h72l4 11H30z', '#e5ae33')
    + shade(310, 300, 208) + path('M138 196q0-32 32-32h280q32 0 32 32v62H138z', TEAL) + line('M310 172v50', '#185a5d', 4)
    + rect(152, 226, 330, 44, '#3a9a9e', 10) + path('M152 238q0-12 12-12h292q12 0 12 12z', '#4fb0b3') + line('M310 240v28', TEAL, 4)
    + `<ellipse cx="238" cy="237" rx="36" ry="4" fill="#000" opacity=".16"/><ellipse cx="384" cy="237" rx="34" ry="4" fill="#000" opacity=".16"/>`
    + wobbo('happy', 238, 238, 124) + wobbo('hello', 384, 238, 114, { body: ['#6C8CF5', '#4f6fdc'] })
    + [[301, 212], [312, 208], [322, 212], [307, 205], [318, 204]].map(([x, y]) => circle(x, y, 6, '#fff3d6')).join('') + path('M291 212h40l-6 24h-28z', RED) + path('M301 212h6l1 24h-5zM315 212h6l-3 24h-5z', CREAM)
    + path('M112 222q2-20 24-20t24 20v44h308v-44q2-20 24-20t24 20v56q0 8-8 8H120q-8 0-8-8z', '#2c8b8f') + rect(134, 286, 15, 14, WOOD_LOW, 2) + rect(479, 286, 15, 14, WOOD_LOW, 2)
    + plant(566, 300, 1.05),
  wardrobe: line('M24 300V58M312 300V58', WOOD, 9) + line('M16 54H320', WOOD, 9) + line('M8 297h32M296 297h32', WOOD, 8)
    + group('hung', shirt('stripes', 98, 68, CORAL, '#e9705b', [42, 62, 82].map((y) => line(`M-60 ${y}Q0 ${y + 12} 60 ${y}`, CREAM, 8)).join(''))) + group('hung later', shirt('dots', 236, 68, BLUE, '#4674a8', [34, 54, 74, 94].flatMap((y, row) => [-46, -28, -10, 8, 26, 44].map((x) => circle(x + (row % 2) * 9, y, 3.6, CREAM))).join('')))
    + path('M44 300v-9q0-8 9-8h13l8-17h14v34zM96 300v-34h14l8 17h13q9 0 9 8v9z', INK) + rect(44, 296, 44, 5, RED, 2) + rect(96, 296, 44, 5, RED, 2) + rect(196, 258, 84, 42, '#8a5cc2', 4) + rect(190, 250, 96, 13, '#a47bd6', 4) + line('M238 250v50', SUN, 7) + line('M238 249q-16-15-20-4t20 4q16-15 20-4t-20 4', SUN, 5)
    + line('M342 300l16-26M456 300l-16-26', WOOD_LOW, 9) + rect(338, 28, 122, 260, WOOD, 61) + clip('mirror', rect(349, 39, 100, 238, '#fff', 50), rect(349, 39, 100, 238, '#d3e8ec') + rect(349, 246, 100, 40, '#b9d5da') + `<g transform="translate(798 0) scale(-1 1)">${wobbo('calm', 399, 264, 106, { wink: 'wink late', front: DRESSED.front.replaceAll('class="tip"', '') })}</g>` + line('m366 112 30-36M368 138l50-60', '#fff', 6, 'opacity=".6"'))
    + shade(534, 300, 52) + wobbo('calm', 534, 300, 150, { ...DRESSED, wink: 'wink', arms: ['M27 70q-13 2-19-9', 'M93 70q11 4 13 14'] }),
  attic: path('M0 300 244 22h16L598 300h-26L252 40 24 300z', WOOD_LOW) + path('M150 168h240l16 13H138z', WOOD) + circle(252, 104, 41, WOOD) + `<circle class="view" cx="252" cy="104" r="32"/><g class="night"><circle cx="236" cy="92" r="1.6"/><circle cx="242" cy="118" r="1.6"/></g><circle class="orb" cx="266" cy="93" r="9"/>` + line('M252 72v64M220 104h64', WOOD, 5)
    + line('M198 181v22', INK, 3) + `<circle class="glow" cx="198" cy="216" r="27"/>` + circle(198, 215, 10, SUN) + rect(192, 200, 12, 8, INK, 2)
    + box(70, 300, 86, 58) + box(88, 242, 54, 40) + words(113, 286, 17, 'Someday') + line('M156 242l-34 6M156 242l-27 20M156 242l-7 32M134 246q3 6 1 12M134 258q8 1 15 8M142 244.5q2 4 1 7M143 252q5 0 9 4M88 202l20 3M88 202l15 14M88 202l3 20M101 204.5q-3 4-2 8M99 212q-5 0-9 3', '#f6efff', 1.8) + group('thread', line('M157 181v26', '#a89bbd', 1.5)) + group('spider', circle(157, 211, 5.5, '#4a3b5c') + line('M153 208l-6-4M152 211h-7M153 214l-5 5M161 208l6-4M162 211h7M161 214l5 5', '#4a3b5c', 1.6) + circle(155, 210, 1.3, '#fff') + circle(159, 210, 1.3, '#fff'))
    + rect(172, 262, 132, 38, OAK, 4) + path('M166 264v-8q0-30 30-30h84q30 0 30 30v8z', WOOD) + rect(192, 226, 12, 74, WOOD_LOW) + rect(272, 226, 12, 74, WOOD_LOW) + rect(226, 252, 24, 24, SUN, 4) + circle(238, 262, 4, INK) + line('M238 262v6', INK, 3)
    + box(428, 300, 82, 42) + trophy(334, 168, 0.5)
    + shade(370, 300, 46) + wobbo('sleepy', 370, 300, 132, { front: '<g transform="translate(120 0) scale(-1 1)">' + path('M26 40Q28 5 62 3Q104 4 107 46Q100 32 92 32L94 40Q60 24 26 40Z', BLUE) + line('M43 13q5 8 4 16M62 7q3 9 1 18M81 11q-1 8 2 17', CREAM, 4) + line('M26 41Q60 24 94 41', CREAM, 10) + circle(107, 48, 7, CREAM) + '</g>' }),
  kitchen: rect(20, 48, 112, 252, TEAL, 10) + rect(20, 130, 112, 5, '#185a5d') + rect(30, 292, 92, 8, '#185a5d') + line('M118 84v30M118 152v46', CREAM, 6)
      + `<g transform="rotate(-4 62 90)">${rect(40, 68, 44, 44, SUN)}${line('m48 79 3 3 5-6M62 80h14M48 94l3 3 5-6M62 95h14', INK, 2.6)}${circle(62, 68, 4, RED)}</g>` + `<g transform="rotate(3 64 180)">${rect(42, 156, 46, 54, CREAM)}${circle(65, 181, 13, CORAL)}${line('M61 179v1M67 180l2 2 3-4M60 186q5 4 10 0', INK, 2)}${circle(65, 156, 4, BLUE)}</g>`
    + rect(168, 28, 156, 92, INK, 8) + rect(177, 37, 138, 74, CREAM, 3) + [[184, CORAL], [229, GREEN], [274, '#8a5cc2']].map(([x, fill], i) => circle(x + 6, 50, 6, fill) + rect(x + 15, 47, 18, 5, fill, 2) + [64, 77, 90].slice(0, 3 - (i % 2)).map((y) => circle(x + 4, y + 2, 2.8, 'none', 'stroke="#54616a" stroke-width="1.6"') + rect(x + 11, y, 22, 4, '#c9b4ad', 2)).join('')).join('')
    + line('M346 46h76', STEEL_LOW, 5) + line('M362 46v44', OAK, 6) + circle(362, 96, 11, OAK) + line('M384 46v34', STEEL, 5) + path('M373 78h22v24q0 5-5 5h-12q-5 0-5-5z', STEEL) + line('M379 84v16M384 84v16M389 84v16', STEEL_LOW, 2.4) + line('M408 46v30', STEEL, 5) + path('M397 76h22a11 11 0 0 1-22 0z', STEEL)
    + rect(140, 204, 286, 96, '#e0b07e') + rect(140, 292, 286, 8, '#b98556') + rect(134, 194, 298, 13, WOOD, 3) + rect(150, 216, 76, 68, OAK, 4) + rect(340, 216, 76, 68, OAK, 4) + line('M212 242v16M354 242v16', CREAM, 5)
      + rect(236, 212, 94, 80, STEEL_LOW, 5) + rect(246, 234, 74, 48, '#2b3540', 4) + circle(283, 262, 16, SUN, 'opacity=".35"') + path('M262 274q0-20 21-20t21 20z', OAK) + line('M274 260l4 8M286 258l4 8', '#8a4b33', 3) + [250, 266, 300, 316].map((x) => circle(x, 223, 4, CREAM)).join('')
    + group('steam', line('M274 141q-5-5 0-9t0-9M291 141q-5-5 0-9t0-9', '#b9a7a4', 3.4)) + rect(250, 158, 66, 36, RED, 6) + rect(250, 166, 66, 5, '#b93c2a') + rect(244, 152, 78, 9, '#b93c2a', 4) + circle(283, 149, 5, INK) + line('M243 172h-6M323 172h6', INK, 7)
    + path('M158 176h64q-3 18-20 18h-24q-17 0-20-18z', CREAM) + circle(175, 168, 11, RED) + circle(205, 168, 11, '#f08a2c') + circle(190, 163, 12, SUN) + path('M158 176h64q-1 6-4 10h-56q-3-4-4-10z', CREAM)
    + path('M338 187h82q-3 7-14 7h-54q-11 0-14-7z', CREAM) + [182, 173.5, 165, 156.5].map((y, i) => { const x = 379 + [0, 2, -1.5, 1][i]; return rect(x - 31, y - 4, 62, 9, '#f7d08a', 4.5) + rect(x - 30, y - 4.5, 60, 5.5, '#dd9440', 2.75) }).join('')
      + path('M353 153q27-5 54 0 4 1 3 5l-1 9q-3 4-5 0l-1-6q-3-3-5 0v15q-3 4-6 0v-13q-3-3-5 1v3q-3 3-5 0v-5q-12-3-17 0v7q-3 4-5 0v-7q-5 0-7-4t0-5z', '#a8571c') + path('M358 154q20-3 38-1', 'none', 'stroke="#d98b45" stroke-width="2"') + path('M368 150l11-5 13 4-11 6z', '#fff0a8') + path('M368 150v4l13 5 11-5.5V149l-11 6z', '#f5d25c')
    + shade(472, 300, 54) + wobbo('calm', 472, 300, 158, { swing: 'toss', arms: ['M27 70q-11 4-13 14', 'M93 68q14-2 19-16'],
      front: path('M33 20Q16 16 22 1Q28-12 42-7Q50-22 65-17Q76-15 79-7Q96-11 99 4Q101 17 87 20Z', '#fff') + line('M47 8q1 7-1 12M61 5v14M75 8q-1 7 1 12', '#d9d2cc', 3) + path('M32 18Q60 9 88 18L90 33Q60 22 30 33Z', '#efe9e4'),
      behind: group('toss', group('flip', PANCAKE) + line('M111 53 128 48', INK, 6) + path('M125 42h36q-1 12-10 12h-16q-9 0-10-12z', STEEL_LOW)) }),
  cellar: [[30, 44], [92, 44], [61, 68], [404, 30], [466, 30], [435, 54], [540, 110], [30, 156], [509, 86], [548, 30]].map(([x, y]) => rect(x, y, 54, 18, 'currentColor', 3, 'opacity=".09"')).join('')
    + line('M0 16h184q16 0 16 16v12', STEEL, 12) + rect(128, 8, 14, 16, STEEL_LOW, 3) + rect(190, 34, 20, 8, STEEL_LOW, 2)
    + rect(140, 42, 128, 258, '#232c36', 8) + [54, 92, 130, 168, 206].map((y, i) => rect(152, y, 104, 30, '#3a4754', 4) + circle(166, y + 15, 4.5, '#6fd3a4', `class="blink" style="animation-delay:${-i * 0.7}s"`) + circle(180, y + 15, 4.5, i === 3 ? SUN : '#6fd3a4', `class="blink" style="animation-delay:${-i * 1.1}s"`) + line(`M196 ${y + 10}h48M196 ${y + 20}h${30 + (i % 3) * 8}`, '#6d7c8a', 4)).join('') + rect(152, 246, 104, 42, '#3a4754', 4) + line('m187 267 10 10 20-22', '#6fd3a4', 8)
    + rect(302, 126, 176, 9, WOOD) + path('M316 135h7v14zM457 135h7v14z', WOOD_LOW) + rect(302, 212, 96, 9, WOOD) + path('M316 221h7v14zM377 221h7v14z', WOOD_LOW) + [[310, 82, CORAL], [352, 82, SUN], [394, 82, GREEN], [436, 82, BLUE]].map(([x, y, fill]) => rect(x, y + 8, 32, 36, fill, 7) + rect(x + 3, y, 26, 10, STEEL_LOW, 3) + rect(x + 5, y + 20, 22, 14, CREAM, 2) + line(`M${x + 10} ${y + 27}h12`, INK, 2.4)).join('')
    + rect(316, 158, 68, 54, '#d3e8ec', 9) + rect(321, 150, 58, 11, STEEL_LOW, 3) + clip('jar', rect(316, 161, 68, 51, '#fff', 9), `<g transform="translate(350 185)">${bug('two', GREEN, '#3f7a60')}${bug('one', RED, '#2a0e17')}</g>`) + rect(316, 186, 68, 19, CREAM) + words(350, 200.5, 15, 'Bugs') + line('M323 170v30', '#fff', 3, 'opacity=".7"')
    + box(24, 300, 96, 66) + box(42, 234, 60, 44)
    + `<circle class="glow" cx="560" cy="252" r="52"/>` + shade(482, 300, 56) + wobbo('working', 482, 300, 164, { arms: ['M27 70q-11 4-13 14', 'M93 66q17 2 23-9'], behind: line('M108 68q0-11 8-11t8 11', INK, 3) + rect(105, 70, 22, 24, SUN, 3) + path('M116 75q6 7 0 14q-6-7 0-14z', CORAL) + rect(102, 66, 28, 6, INK, 2) + rect(102, 92, 28, 6, INK, 2) }),
  door: rect(46, 14, 188, 286, WOOD, 6) + clip('out', rect(66, 34, 148, 266, '#fff'), `<path class="view" d="M66 34h148v266H66z"/><g class="night"><circle cx="142" cy="60" r="2"/><circle cx="160" cy="112" r="1.8"/></g><circle class="halo" cx="184" cy="80" r="27"/><circle class="orb" cx="184" cy="80" r="17"/>`
      + rect(154, 180, 38, 40, CREAM) + path('m146 182 27-23 27 23z', BLUE) + rect(168, 193, 11, 30, WOOD) + path('M66 226C110 216 140 208 173 208S204 212 214 215V300H66z', GREEN) + path('M168 208h11q4 18 14 30t-6 62h-56q34-30 30-50t7-42z', '#f0d9b5')
      + path('M66 34H214V40H72V300H66z', '#000', 'opacity=".18"') + path('M126 283 66 300H150z', '#000', 'opacity=".16"') + LEAF)
    + line('M58 288V26h164v262', WOOD_LOW, 4) + rect(40, 290, 200, 10, '#a9a29c', 2) + rect(40, 290, 200, 4, '#c9c2bb', 2)
    + `<g transform="rotate(180 323 261)">${box(262, 300, 122, 78) + words(323, 284, 21, 'FRAGILE') + line('M273 284v-14M268 275l5-6 5 6M373 284v-14M368 275l5-6 5 6', WOOD_LOW, 3)}</g>` + box(276, 222, 94, 60) + line('m300 200 8 8 16-18', INK, 5) + box(292, 162, 60, 38) + plant(322, 124, 0.6)
    + shade(452, 300, 54) + wobbo('hello', 452, 300, 162) + box(526, 300, 80, 56) + line('M540 272h32M540 284h20', WOOD, 4) + rect(540, 212, 52, 32, BLUE, 3) + line('M566 212v32M540 228h52', CREAM, 5) + line('M566 211q-13-13-17-3t17 3q13-13 17-3t-17 3', CREAM, 4),
}
export const scene = (id) => `<svg class="scene" viewBox="0 0 610 300" aria-hidden="true">${SCENES[id].replaceAll(INK, 'var(--iron)')}</svg>`

const tree = (x, y, size) => `<path transform="translate(${x} ${y}) scale(${size})" d="M0-138 27-76H15L40 6H-40L-15-76H-27Z"/>`
const KEYS = `<g class="jingle"><circle cx="112" cy="50" r="8" stroke="${STEEL}" stroke-width="3.4"/>${line('M108 58 102 82M102 82l6 1.5M103.5 75l5 1.3', SUN, 4.6)}${circle(109, 60, 5.4, SUN)}${line('M116 58 122 80M122 80l-6 1.8M120 73l-4.5 1.3', STEEL_LOW, 4.6)}${circle(116, 60, 5.4, STEEL_LOW)}</g>`

/** The end of the page: the hills of the front page, with the house of the top of this page. */
export const hills = (rooms) => `<svg class="land" viewBox="0 440 1600 450"><g class="stars"><circle cx="90" cy="470" r="2"/><circle cx="250" cy="530" r="1.6"/><circle cx="400" cy="462" r="2.2"/><circle cx="870" cy="500" r="1.7"/><circle cx="980" cy="470" r="1.6"/><circle cx="1370" cy="480" r="2.2"/><circle cx="1450" cy="560" r="1.6"/><circle cx="1540" cy="490" r="2"/></g>
<g class="sun"><circle cx="560" cy="592" r="104" opacity=".14"/><circle cx="560" cy="592" r="74" opacity=".18"/><circle cx="560" cy="592" r="47"/></g>
<path class="far" d="M1600 640C1440 590 1300 560 1130 590s-330 70-540 4-390-64-590 6V890H1600Z"/>
<path class="mid" d="M1600 738C1490 704 1420 665 1320 665H1020C890 665 850 744 640 726S220 640 0 692V890H1600Z"/>
<path class="way" d="M1070 665C1050 700 950 690 944 728S860 770 830 820H900C920 780 1010 766 1010 730S1066 700 1092 665Z"/>
<a href="#top" class="home-again"><title>Back to the house</title>${house(rooms, { far: true })}</a>
<path class="near" d="M1600 820C1380 770 1180 782 960 808S440 812 0 758V890H1600Z"/>
<g class="near">${tree(1480, 806, 1) + tree(1415, 800, 0.68) + tree(560, 818, 0.64) + tree(495, 818, 0.95) + tree(250, 796, 0.8) + tree(195, 790, 0.55)}</g>
<ellipse cx="770" cy="821" rx="52" ry="6" opacity=".18"/>${wobbo('hello', 770, 821, 176, { arms: ['M27 70q-11 4-13 14', 'M93 68q14-4 18-25'], front: KEYS })}</svg>`
