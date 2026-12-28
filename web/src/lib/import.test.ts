import { expect, test } from 'vitest'
import { deflateRawSync } from 'node:zlib'
import { readCsv, readImport, readSchedule, readZip } from './import'

const today = '2026-12-28' // A Monday.
let ids = 0
const read = (name: string, text: string | Uint8Array<ArrayBuffer>) =>
  readImport(name, typeof text === 'string' ? new TextEncoder().encode(text) : text, today, () => String(++ids))

const CSV = `\uFEFFTYPE,CONTENT,DESCRIPTION,IS_COLLAPSED,PRIORITY,INDENT,AUTHOR,RESPONSIBLE,DATE,DATE_LANG,TIMEZONE,DURATION,DURATION_UNIT,DEADLINE,DEADLINE_LANG
meta,view_style=board,,,,,,,,,,,,,
task,Loose,,,4,1,Anna (1),,,en,Europe/Amsterdam,,None,,
,,,,,,,,,,,,,,
section,"Chores, daily",,,,,,,,,,,,,
task,"Say ""hi"" @people now @fun","Two
lines",,1,1,Anna (1),,every! 3 days at 9am,en,Europe/Amsterdam,,None,2027-01-05,en
note,First comment,,,,,Anna (1),,2026-11-01T16:08:00Z,,,,,,
task,Child,,,2,2,Anna (1),,jeden Tag,de,Europe/Amsterdam,,None,,
task,Grandchild,,,3,3,Anna (1),,,en,Europe/Amsterdam,,None,,
section,Later,,,,,,,,,,,,,
task,Last,,,4,1,Anna (1),,,en,Europe/Amsterdam,,None,,
`

test('splits CSV', () => {
  expect(readCsv('a,"b ""c"", d",\r\n\r\n"x\ny",,z')).toEqual([['a', 'b "c", d', ''], ['x\ny', '', 'z']])
  expect(readCsv('a,b\n1,')).toEqual([['a', 'b'], ['1', '']])
})

test('reads a project', async () => {
  const [project] = await read('Home [2203306141].csv', CSV)
  expect(project).toMatchObject({ name: 'Home', inbox: false, layout: 'board', sections: ['Chores, daily', 'Later'], unclear: ['jeden Tag'] })
  const [loose, hi, child, grandchild, last] = project.tasks
  expect(project.tasks).toHaveLength(5)
  expect(loose.section).toBeUndefined()
  expect(hi).toMatchObject({
    section: 0,
    task: { content: 'Say "hi" now', description: 'Two\nlines\n\nDeadline: 2027-01-05', priority: 1, labels: ['people', 'fun'], due_date: today, due_time: '09:00', recurrence: 'FREQ=DAILY;INTERVAL=3;FROM=DONE' },
    comments: [{ content: 'First comment', at: Date.UTC(2026, 10, 1, 16, 8) }],
  })
  expect(child).toMatchObject({ parent: 1, task: { description: 'Date: jeden Tag', priority: 2 } })
  expect(grandchild.parent).toBe(1)
  expect(last).toMatchObject({ section: 1 })
  expect(last.parent).toBeUndefined()
  expect((await read('Inbox [1].csv', CSV))[0].inbox).toBe(true)
  await expect(read('x.csv', 'a,b\n1,2')).rejects.toThrow('columns are missing')
})

test.each([
  ['2027-03-01', { due_date: '2027-03-01' }],
  ['2027-03-01T09:30:00', { due_date: '2027-03-01', due_time: '09:30' }],
  ['Dec 26', { due_date: '2026-12-26' }],
  ['26 Dec 14:00', { due_date: '2026-12-26', due_time: '14:00' }],
  ['Jan 5', { due_date: '2027-01-05' }],
  ['Jan 5 2025', { due_date: '2025-01-05' }],
  ['every day', { due_date: today, recurrence: 'FREQ=DAILY' }],
  ['every 26 dec', { due_date: '2027-12-26', recurrence: 'FREQ=YEARLY' }],
  ['every 15th Apr', { due_date: '2027-04-15', recurrence: 'FREQ=YEARLY' }],
  ['every full moon', undefined],
  ['every day until March', undefined],
  ['', {}],
])('understands %s', (text, expected) => {
  const schedule = readSchedule(text, 'en', today)
  expect(schedule && JSON.parse(JSON.stringify(schedule))).toEqual(expected)
})

/** Build a ZIP file the way most tools do. */
function zip(files: [string, string][]) {
  const parts: Buffer[] = []
  const list: Buffer[] = []
  let offset = 0
  for (const [name, text] of files) {
    const data = deflateRawSync(text)
    const local = Buffer.alloc(30)
    local.writeUInt32LE(0x04034b50)
    local.writeUInt16LE(Buffer.byteLength(name), 26)
    const central = Buffer.alloc(46)
    central.writeUInt32LE(0x02014b50)
    central.writeUInt16LE(8, 10)
    central.writeUInt32LE(data.length, 20)
    central.writeUInt16LE(Buffer.byteLength(name), 28)
    central.writeUInt32LE(offset, 42)
    parts.push(local, Buffer.from(name), data)
    list.push(central, Buffer.from(name))
    offset += 30 + Buffer.byteLength(name) + data.length
  }
  const end = Buffer.alloc(22)
  end.writeUInt32LE(0x06054b50)
  end.writeUInt16LE(files.length, 10)
  end.writeUInt32LE(offset, 16)
  return new Uint8Array(Buffer.concat([...parts, ...list, end]))
}

test('reads ZIP files', async () => {
  expect(await readZip(zip([['é.csv', 'x'], ['b', 'y'.repeat(9000)]]))).toEqual([['é.csv', 'x'], ['b', 'y'.repeat(9000)]])
  const projects = await read('backup.zip', zip([['Home [1].csv', CSV], ['Work [2].csv', CSV], ['notes.txt', '']]))
  expect(projects.map(({ name }) => name)).toEqual(['Home', 'Work'])
  await expect(read('x.zip', 'nothing')).rejects.toThrow("can't be read")
})

test('reads our own export', async () => {
  const task = (id: string, extra: object) => ({ id, project_id: 'p', content: id, description: '', priority: 4, labels: [], section_id: null, parent_id: null, completed_at: null, created_at: 5, ...extra })
  const [project] = await read('wobbo.json', JSON.stringify({
    user: { name: 'Anna' },
    projects: [{ id: 'p', name: 'Home', color: 'teal', layout: 'list', archived: true, is_inbox: false }],
    sections: [{ id: 's', project_id: 'p', name: 'A' }],
    tasks: [task('child', { parent_id: 'parent' }), task('parent', { section_id: 's', completed_at: 9 })],
    comments: [{ task_id: 'parent', user_name: 'Ben', content: 'Hi', created_at: 7 }],
  }))
  expect(project).toMatchObject({ archived: true, sections: ['A'] })
  expect(project.tasks[0]).toMatchObject({ section: 0, completed_at: 9, comments: [{ content: 'Ben: Hi', at: 7 }] })
  expect(project.tasks[1]).toMatchObject({ parent: 0 })
  await expect(read('x.json', '[]')).rejects.toThrow("isn't an export")
})
