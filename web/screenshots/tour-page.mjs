// Writes website/tour/index.html from tour.mjs, with `npm run tour:page`.
import { existsSync, writeFileSync } from 'node:fs'
import { ROOMS } from './tour.mjs'
import { house, hills, scene } from './tour-drawings.mjs'
import { FOLDER } from './tour-pictures.mjs'

const DEVICES = { computer: ['Computer', 1920, 1200], android: ['Android', 640, 1422], iphone: ['iPhone', 640, 1391] }
const escape = (text) => text.replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;')

/** For both themes, and only loaded for the device that's shown. */
function picture(stop, device, { eager = false, as = device } = {}) {
  const [name, width, height] = DEVICES[device]
  for (const end of ['', '-dark']) if (!existsSync(`${FOLDER}${device}/${stop.id}${end}.webp`)) throw Error(`There is no picture ${device}/${stop.id}${end}, take it first`)
  return `<picture class="${as === 'computer' ? 'screen' : as === 'tablet' ? 'tablet' : `phone ${as}`}"><source media="(prefers-color-scheme: dark)" srcset="${device}/${stop.id}-dark.webp"><img src="${device}/${stop.id}.webp" width="${width}" height="${height}" alt="${escape(stop.title)}, on ${device === 'iphone' ? 'an iPhone' : device === 'android' ? 'Android' : as === 'tablet' ? 'a tablet' : 'a computer'}"${eager ? '' : ' loading="lazy"'}></picture>`
}

function stopHtml(stop, everywhere) {
  const devices = Object.keys(DEVICES).filter((device) => stop[device])
  const always = stop.tablet || everywhere
  const shots = always
    ? `<a class="shot always" href="computer/${stop.id}.webp">${picture(stop, 'computer', { as: stop.tablet ? 'tablet' : 'computer' })}</a>`
    : devices.map((device) => `<a class="shot ${device}" href="${device}/${stop.id}.webp">${picture(stop, device)}</a>`).join('\n')
  return `<li class="stop${stop.wide ? ' wide-stop' : ''}${always ? ' always' : ''}${stop.tablet ? ' on-tablet' : ''}" data-on="${always ? 'computer android iphone' : devices.join(' ')}">
<div class="caption"><h3>${escape(stop.title)}</h3><p>${escape(stop.text)}</p></div>
${shots}
</li>`
}

const today = ROOMS[0].stops[0]
const ICONS = {
  computer: '<path d="M3 5h18v11H3zM9 20h6M12 16v4"/>',
  android: '<rect x="6.5" y="2.5" width="11" height="19" rx="2.5"/><path d="M12 5.4v.1"/>',
  iphone: '<rect x="6.5" y="2.5" width="11" height="19" rx="3"/><path d="M10.5 5.2h3"/>',
}
const icon = (paths) => `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`
const choices = (name) => Object.entries(DEVICES).map(([device, [title]]) => `<label><input type="radio" name="${name}" value="${device}"><span>${icon(ICONS[device])}${title}</span></label>`).join('')
const moon = `<button type="button" class="theme" aria-label="Dark" aria-pressed="false">${icon('<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>')}</button>`

const page = `<!DOCTYPE html>
<!-- Written by web/screenshots/tour-page.mjs, change it there. -->
<html lang="en" data-device="computer">
<head>
<meta charset="utf-8">
<title>Look around in Wobbo</title>
<meta name="description" content="A tour of Wobbo in pictures: on a computer, on Android and on an iPhone, in light and dark.">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#ffa566" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#2f120b" media="(prefers-color-scheme: dark)">
<link rel="canonical" href="https://wobbo.app/tour/">
<link rel="icon" href="../assets/icon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="../assets/apple-touch-icon.png">
<meta property="og:title" content="Look around in Wobbo">
<meta property="og:description" content="A tour of Wobbo in pictures: on a computer, on Android and on an iPhone, in light and dark.">
<meta property="og:type" content="website">
<meta property="og:url" content="https://wobbo.app/tour/">
<meta property="og:image" content="https://wobbo.app/assets/share.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="preload" href="../assets/young-serif.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="../style.css">
<link rel="stylesheet" href="tour.css">
<!-- Before anything shows, so that it begins with the right pictures. -->
<script src="start.js"></script>
</head>
<body>
<a class="skip" href="#main">Skip to the text</a>
<header class="entrance">
<nav aria-label="Pages"><div class="wide">
<a class="logo" href="../"><svg class="badge" viewBox="0 0 512 512" width="34" height="34" aria-hidden="true"><rect width="512" height="512" rx="116"/><circle cx="172" cy="206" r="34"/><path d="M282 206l34 34 68-76M150 316c50 74 162 74 212 0"/></svg>Wobbo</a>
<a href="../tour/" aria-current="page">Tour</a>
<a href="../features/">Features</a>
<a class="extra" href="../kitchen/">Kitchen</a>
<a class="extra" href="../self-host/">Self-host</a>
<a class="extra" href="https://github.com/timvisee/wobbo">GitHub</a>
<a class="try-demo" href="https://demo.wobbo.app/"><b><span>Try the </span>demo</b><svg viewBox="0 0 50 30" aria-hidden="true"><circle cx="16" cy="10" r="3.2"/><circle class="open" cx="34" cy="10" r="3.2"/><path class="wink" d="M29 10l3.5 3.5L40 6"/><path d="M16 20q9 8 18 0"/></svg></a>
</div></nav>
<div class="wide welcome"><div><h1>Come in, look around.</h1><p class="lead">I’m Wobbo, a home for your tasks. This is where I live. Pick a room, or just wander.</p></div>
${house(ROOMS)}</div>
<div class="wide trio">${picture(today, 'android', { eager: true })}${picture(today, 'computer', { eager: true })}${picture(today, 'iphone', { eager: true })}</div>
</header>
<main id="main">
${ROOMS.map((room) => `<section class="in ${room.id}${room.everywhere ? ' same' : ''}" id="${room.id}"><div class="wide">
<div class="sign"><div><p>${escape(room.name)}</p><h2>${escape(room.title)}</h2><p class="lead">${escape(room.text)}</p>${room.more ? `<p class="further"><a href="${room.more[0]}">${room.more[1]}</a></p>` : ''}</div>${scene(room.id)}</div>
<ul class="stops" data-count="${room.stops.filter((stop) => stop.computer && !stop.wide).length}">
${room.stops.map((stop) => stopHtml(stop, room.everywhere)).join('\n')}
</ul></div></section>`).join('\n')}
<section class="keys sky"><div class="wide"><h2>That’s the house. Want the keys?</h2><p class="lead">Try me with examples first, without signing up. Or run me on your own server, which takes a few minutes.</p><div class="buttons"><a class="button" href="https://demo.wobbo.app/">Try the demo</a><a class="button plain" href="../self-host/">Run it yourself</a></div></div>
${hills(ROOMS)}</section>
</main>
<footer><div class="wide">
<p>Made by <a href="https://timvisee.com">timvisee</a>, open source under the <a href="https://github.com/timvisee/wobbo/blob/master/LICENSE">AGPL</a></p>
<a href="../tour/">Tour</a>
<a href="../features/">Features</a>
<a href="../kitchen/">Kitchen</a>
<a href="../self-host/">Self-host</a>
<a href="https://github.com/timvisee/wobbo/blob/master/docs/README.md">Documentation</a>
<a href="https://github.com/timvisee/wobbo/blob/master/docs/api.md">API</a>
<a href="https://github.com/timvisee/wobbo">GitHub</a>
</div></footer>
<nav class="map" id="map" aria-label="Rooms" hidden>${house(ROOMS, { map: true })}</nav>
<div class="switch" id="switch" hidden><fieldset><legend class="hidden">Show pictures of</legend>${choices('device')}</fieldset>${moon}</div>
<dialog id="large" aria-labelledby="large-title">
<div class="bar"><fieldset><legend class="hidden">Show it on</legend>${choices('large-device')}</fieldset>${moon}<button type="button" data-do="close" aria-label="Close">${icon('<path d="M6 6l12 12M18 6L6 18"/>')}</button></div>
<div class="look"><button type="button" data-do="back" aria-label="Previous picture">${icon('<path d="M15 5l-7 7 7 7"/>')}</button><div id="large-picture"></div><button type="button" data-do="next" aria-label="Next picture" autofocus>${icon('<path d="M9 5l7 7-7 7"/>')}</button></div>
<div class="what" aria-live="polite"><h2 id="large-title"></h2><p id="large-text"></p></div>
</dialog>
<script src="tour.js"></script>
</body>
</html>
`
writeFileSync(`${FOLDER}index.html`, page)
console.log(`${ROOMS.flatMap((room) => room.stops).length} stops in ${ROOMS.length} rooms`)
