import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'

const PROJECTS: [string, string, string, string[]][] = [
  ['h', 'Household', 'green', ['Order cat food', 'Fix the gate', 'Call the plumber', 'Descale the kettle']],
  ['b', 'Book club', 'violet', ['Read until chapter 12', 'Pick the next book', 'Bring snacks']],
  ['m', 'Marathon', 'red', ['Long run on Sunday', 'Buy new shoes', 'Book a physio', 'Plan the last three weeks', 'Find a place to stay']],
  ['s', 'Side project', 'blue', ['Write the first page', 'Ask Sam for feedback']],
]

/** Imitates Todoist, with an account to sync with. */
export async function startTodoist() {
  const everything = {
    projects: PROJECTS.map(([id, name, color], at) => ({ id, name, color, child_order: at })),
    items: PROJECTS.flatMap(([project_id, , , names]) => names.map((content, at) => ({ id: project_id + at, project_id, content, checked: false }))),
    collaborators: [{ id: 'u', full_name: 'Robin', email: 'robin@example.com' }, { id: 'v', full_name: 'Sam', email: 'sam@example.com' }],
    collaborator_states: ['u', 'v'].map((user_id) => ({ project_id: 'h', user_id, state: 'active' })),
  }
  const server = createServer(async (request, response) => {
    let body = ''
    for await (const part of request) body += part
    const form = new URLSearchParams(body)
    const commands = JSON.parse(form.get('commands') ?? '[]') as { uuid: string; temp_id?: string }[]
    response.writeHead(200, { 'content-type': 'application/json' })
    response.end(JSON.stringify({
      sync_token: 't', user: { id: 'u', email: 'robin@example.com' }, ...(form.get('sync_token') === '*' ? everything : { items: [] }),
      sync_status: Object.fromEntries(commands.map(({ uuid }) => [uuid, 'ok'])),
      temp_id_mapping: Object.fromEntries(commands.flatMap(({ temp_id }) => (temp_id ? [[temp_id, `real-${temp_id}`]] : []))),
    }))
  }).listen(0, '127.0.0.1')
  await new Promise((done) => server.once('listening', done))
  return { url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`, stop: () => void server.close() }
}
