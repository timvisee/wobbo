# Webhooks

Under *Settings, API*, you can add addresses that get a request when a task is
added, changed, completed, reopened, deleted or assigned, or when someone comments.
Pick the events and projects, and press *Send a test* to see if it arrives.

```json
{ "version": 1, "id": "…", "type": "task.completed", "timestamp": "2027-01-31T08:15:00.000Z",
  "user": { "id": "…", "name": "Anna" }, "project": { "id": "…", "name": "Home" },
  "task": { "id": "…", "content": "Empty the dryer", … },
  "changes": { "completed_at": { "from": null, "to": "2027-01-31T08:15:00.000Z" } } }
```

- Tasks look the same as in the [API](api.md). Its OpenAPI specification describes everything.
- When there is no answer, it is tried again for about a day. Events stay in order,
  and can arrive twice with the same `id`. The settings show recent deliveries.
- Deleting a project doesn't send events for its tasks.
- A webhook that keeps failing is turned off, and says so in the settings.
- More than 100 tasks changing at once, such as by an import, is a single `project.changed`.
- Requests are signed as described by [Standard Webhooks](https://www.standardwebhooks.com).
  Check that with the secret you get when creating the webhook. For example in Python:

```python
key = base64.b64decode(secret.removeprefix("whsec_"))
text = f"{headers['webhook-id']}.{headers['webhook-timestamp']}.".encode() + body
expected = "v1," + base64.b64encode(hmac.digest(key, text, "sha256")).decode()
valid = hmac.compare_digest(expected, headers["webhook-signature"])
```

Only administrators can use addresses on the network of the server. Change that with
`WOBBO_WEBHOOKS`, see [Configuration](configuration.md).

## Home Assistant

It can react to your tasks. Add a webhook for
`http://homeassistant.local:8123/api/webhook/<a long random text>`, and an automation:

```yaml
triggers:
  - trigger: webhook
    webhook_id: <a long random text>
    allowed_methods: [POST]
    local_only: true
conditions: "{{ trigger.json.type == 'task.completed' and trigger.json.task.content == 'Vacuum' }}"
actions:
  - action: vacuum.return_to_base
    target: { entity_id: vacuum.downstairs }
```

The other way around, it can add tasks with an API key that can *only add tasks*:

```yaml
rest_command:
  add_task:
    url: https://todo.example.com/api/v1/tasks
    method: post
    headers: { Authorization: !secret wobbo_key } # Bearer wobbo_…
    content_type: application/json
    payload: '{{ {"content": content} | to_json }}'

automation:
  - alias: The dryer is done
    triggers:
      - trigger: numeric_state
        entity_id: sensor.dryer_power
        below: 5
        for: "00:02:00"
    actions:
      - action: rest_command.add_task
        data: { content: "Empty the dryer today @home" }
```
