import { expect, test } from 'vitest'
import { findPeople } from './people'

test('finds people by name and address, without showing them all', () => {
  const people = Array.from({ length: 5000 }, (_, i) => ({ id: `${i}`, name: `Person ${i}`, email: `p${i}@example.com` }))
  expect(findPeople(people, '')).toMatchObject({ more: 4950 })
  expect(findPeople(people, '').shown.length).toBe(50)
  expect(findPeople(people, ' 4999  PERSON').shown.map(({ id }) => id)).toEqual(['4999'])
  expect(findPeople([{ ...people[0], name: 'José' }], 'jose').shown.length).toBe(1)
  expect(findPeople(people, 'p17@')).toMatchObject({ shown: [{ id: '17' }], more: 0 })
})
