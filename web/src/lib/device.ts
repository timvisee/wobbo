// Recognizes browsers by how they introduce themselves. Only used to describe
// sessions, so it knows no more than the common ones.

// The order matters, as most also claim to be some of the others.
const BROWSERS: [RegExp, string][] = [
  [/Edg(e|A|iOS)?\//, 'Edge'],
  [/OPR\/|Opera/, 'Opera'],
  [/Vivaldi\//, 'Vivaldi'],
  [/SamsungBrowser\//, 'Samsung Internet'],
  [/Firefox\/|FxiOS\//, 'Firefox'],
  [/Chrome\/|CriOS\/|Chromium\//, 'Chrome'],
  [/Safari\//, 'Safari'],
]
const SYSTEMS: [RegExp, string, boolean][] = [
  [/iPhone|iPod/, 'iPhone', true],
  [/iPad/, 'iPad', true],
  [/Android/, 'Android', true],
  [/Windows/, 'Windows', false],
  [/Mac OS X|Macintosh/, 'Mac', false],
  [/CrOS/, 'ChromeOS', false],
  [/Linux|X11/, 'Linux', false],
]

export function describeDevice(userAgent: string): { name: string; mobile: boolean } {
  // Our own, such as `Wobbo/1.0 (Android 16; Pixel 9)`.
  const app = /^Wobbo\/\S+ \(Android [^;)]*; ([^)]+)\)/.exec(userAgent)?.[1]
  if (app) return { name: `Wobbo app on ${app}`, mobile: true }
  const browser = BROWSERS.find(([pattern]) => pattern.test(userAgent))?.[1]
  const [, system, mobile = false] = SYSTEMS.find(([pattern]) => pattern.test(userAgent)) ?? []
  const name = browser && system ? `${browser} on ${system}` : (browser ?? system)
  // Something else, such as `curl/8.1`.
  return { name: name ?? (userAgent.split(/[/\s]/)[0] || 'Unknown device'), mobile }
}
