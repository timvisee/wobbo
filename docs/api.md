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
under `/api` are for the web interface, and can change at any time.

## Conventions

- Requests and responses are JSON. Unknown fields in requests are refused.
- Moments are in UTC, like `2027-01-31T08:15:00.000Z`. Due dates and times have no timezone.
- Lists have `items` and a `next_cursor`. Pass that as `cursor` to get the next page, until
  it's null.
- Errors have a `code` for programs, and a `message` for people. What a key has no
  access to gives a 404, as if it doesn't exist.

## What you can do

| Request | |
| --- | --- |
| `GET /key` | Show what the key allows |
| `GET /projects` | List projects |
| `POST /projects` | Add a project |
| `GET /projects/{id}` | Show a project |
| `GET /projects/{id}/members` | List people in a project |
| `GET /activity` | List activity |
| `GET /sections` | List sections of a project |
| `POST /sections` | Add a section |
| `GET /tasks` | List tasks |
| `POST /tasks` | Add a task |
| `GET /tasks/{id}` | Show a task |
| `PATCH /tasks/{id}` | Change a task |
| `DELETE /tasks/{id}` | Move a task to the trash |
| `POST /tasks/{id}/complete` | Complete a task |
| `POST /tasks/{id}/reopen` | Reopen a completed task |
| `GET /tasks/{id}/comments` | List comments on a task |
| `POST /tasks/{id}/comments` | Add a comment to a task |

Renaming and deleting projects and sections is not part of it.

## Examples

```sh
API=https://todo.example.com/api/v1
AUTH="Authorization: Bearer $KEY"

# What is due up to the end of January
curl -H "$AUTH" "$API/tasks?due_to=2027-01-31"

# Add a task to a project, exactly as written
curl -H "$AUTH" "$API/tasks" --json '{"title": "Read p1 of the manual", "project_id": "…"}'

# Complete a task
curl -H "$AUTH" -X POST "$API/tasks/$ID/complete"
```

Is something else supposed to happen when a task changes? Use a
[webhook](webhooks.md) instead of asking again and again.
