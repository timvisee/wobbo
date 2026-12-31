import { expect, test } from 'vitest'
import { appLink } from './app-link'

const parts = (link: string | undefined) => Object.fromEntries(new URL(link!).searchParams)

test('links to the same page in the app', () => {
  expect(appLink('https://todo.example.com', '/project/a1', null, 'anna')).toMatch(/^com\.timvisee\.wobbo:\/open\?/)
  expect(parts(appLink('http://10.0.0.2:8080', '/label/a%20b', null, 'anna'))).toEqual({ server: 'http://10.0.0.2:8080', page: '/label/a%20b', user: 'anna' })
  expect(parts(appLink('https://todo.example.com', '/today', 't1', 'anna')).page).toBe('/task/t1')
  expect(parts(appLink('https://todo.example.com', '/', null, 'anna')).page).toBe('/')
})

test('not to what is only on the website', () => {
  for (const path of ['/settings', '/settings/api', '/admin', '/setup', '/connect-app', '/invite/abc', '/reset/abc']) expect(appLink('https://todo.example.com', path, null, 'anna')).toBeUndefined()
})
