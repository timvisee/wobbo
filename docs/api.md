# API

Create a key under *Settings, API*. A key can only add tasks, read, or read and
write. It can also be limited to certain projects, and expire.

```sh
curl https://todo.example.com/api/v1/tasks \
  -H "Authorization: Bearer $KEY" \
  --json '{"content": "Water the plants tomorrow at 9:00 p2 @home"}'
```

Dates, repeats, priorities, labels and such in `content` are recognized, as in the
app. Use `title` instead of `content` to keep the text exactly as it is.

Your server has the OpenAPI specification at `/api/v1/openapi.json`, also found in
[`docs/openapi.json`](openapi.json). Version 1 stays compatible. Other paths
under `/api` are for the web interface, and can change at any time. The exception is `/api/sync/v1`, with which servers
[stay in sync](sync-format.md).

## Conventions

- Requests and responses are JSON. Unknown fields in requests are refused.
- Moments are in UTC, like `2027-01-31T08:15:00.000Z`. Due dates and times have no timezone.
- Lists have `items` and a `next_cursor`. Pass that as `cursor` to get the next page, until
  it's null.
- Errors have a `code` for programs, and a `message` for people. Something in a project
  that a key has no access to gives a 404, as if it doesn't exist. Something that a key isn't allowed to do gives a 403.
- A key can make 1000 requests per minute. `RateLimit-Remaining` says how many are left. After
  that you get a 429, with the seconds to wait in `Retry-After`. Administrators can also limit all requests from one address, 3000 per minute by default.
- Not sure whether a `POST` arrived? Give it an `Idempotency-Key` with something unique. Sending it
  again within a day gives the same answer, instead of adding things twice.

## What you can do

| Request | |
| --- | --- |
| `GET /key` | Show what the key allows |
| `GET /projects` | List projects |
| `POST /projects` | Add a project |
| `GET /projects/{id}` | Show a project |
| `PATCH /projects/{id}` | Change a project |
| `DELETE /projects/{id}` | Delete an archived project, with its tasks |
| `GET /projects/{id}/members` | List people in a project |
| `GET /activity` | List activity |
| `GET /sections` | List sections of a project |
| `POST /sections` | Add a section |
| `GET /sections/{id}` | Show a section |
| `PATCH /sections/{id}` | Rename or archive a section |
| `DELETE /sections/{id}` | Delete a section, its tasks go to the trash |
| `GET /labels` | List labels |
| `PATCH /labels/{name}` | Change a label, everywhere |
| `DELETE /labels/{name}` | Take a label off all tasks |
| `GET /tasks` | List tasks |
| `POST /tasks` | Add a task |
| `GET /tasks/{id}` | Show a task |
| `PATCH /tasks/{id}` | Change a task |
| `DELETE /tasks/{id}` | Move a task to the trash |
| `POST /tasks/{id}/complete` | Complete a task |
| `POST /tasks/{id}/reopen` | Reopen a completed task |
| `GET /tasks/{id}/comments` | List comments on a task |
| `POST /tasks/{id}/comments` | Add a comment to a task |
| `PATCH /comments/{id}` | Change your own comment |
| `DELETE /comments/{id}` | Delete your own comment |

`GET /tasks` can filter by project, section, label, person, priority, dates and text, and
sort with `order`. Completing a task says in `outcome` whether it is `completed`, or
`repeated` and moved on to its next date.

Labels exist across projects, so a key for certain projects can't change them.

## Examples

```sh
API=https://todo.example.com/api/v1
AUTH="Authorization: Bearer $KEY"

# What is due up to the end of January
curl -H "$AUTH" "$API/tasks?due_to=2027-01-31"

# Add a task to a project, exactly as written
curl -H "$AUTH" "$API/tasks" --json '{"title": "Read p1 of the manual", "project_id": "…"}'

# My tasks about the garden, by date
curl -H "$AUTH" "$API/tasks?search=garden&assignee_id=me&order=due"

# Add a task just once, however often this is sent
curl -H "$AUTH" -H "Idempotency-Key: backup-2027-01-31" "$API/tasks" --json '{"title": "Check the backup"}'

# Complete a task
curl -H "$AUTH" -X POST "$API/tasks/$ID/complete"
```

Is something else supposed to happen when a task changes? Use a
[webhook](webhooks.md) instead of asking again and again.
