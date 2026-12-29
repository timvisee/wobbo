import { expect, test } from 'vitest'
import { outline, qr } from './qr'

const draw = (text: string) => qr(text)!.map((row) => row.map((on) => (on ? '#' : '.')).join(''))

test('draws a link', () => {
  const rows = draw('https://a.nl')
  // Another program could read this, like all sizes up to the largest.
  expect(rows.join('\n')).toMatchInlineSnapshot(`
    "#######..#..#.#######
    #.....#.##....#.....#
    #.###.#..#.#..#.###.#
    #.###.#...###.#.###.#
    #.###.#.#.###.#.###.#
    #.....#..#.#..#.....#
    #######.#.#.#.#######
    .........##..........
    #.#.#.#..#..#...#..#.
    ####...##.##..###...#
    ########.#.#.#..#.###
    #.###...#####...#..#.
    ....#.##..##...#.#...
    ........#..#.#.##..##
    #######..##.###.#.###
    #.....#..###.#.##..#.
    #.###.#.##.#.....#.#.
    #.###.#..#.##.#.##.#.
    #.###.#.#.###...#.#.#
    #.....#..####...#..#.
    #######.####....##.##"
  `)
  expect(rows[0]).toMatch(/^#{7}\..*\.#{7}$/)
  expect(rows.at(-1)).toMatch(/^#{7}\./)
})

test('grows with the text, until it is too much to scan', () => {
  expect(qr('x')).toHaveLength(21)
  expect(qr('x'.repeat(660))).toHaveLength(97)
  expect(qr('x'.repeat(700))).toBeNull()
})

test('becomes an outline', () => {
  expect(outline([[true, false], [false, true]])).toBe('M0 0h1v1h-1zM1 1h1v1h-1z')
})
