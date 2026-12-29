# Wobbo

A todo app for yourself, your household or your team, that you host yourself.

- **Projects** shown as a list or board, with sections, colors, favorites and an archive
- **Tasks** with dates, times, repeating schedules, priorities, labels, nested subtasks and comments
- **Quick add** that understands what you type: `Pay rent every 1st 9:00 #Home @money p1`
- **Sharing** of projects by email address or invite link (with a limit on time and uses), and assigning tasks to people
- **Views** for today, the coming weeks, labels and what is assigned to you
- **Statistics** of what you completed, with a daily goal and streaks
- **Reminders** when it's time, and a private **calendar feed** for your calendar app
- **Import** from the backups or CSV exports of another todo app
- **API** with a stable format and limited keys, for scripts and other apps
- **Works offline**, and synchronizes once there is a connection again
- Drag and drop, selecting several tasks (Ctrl or Shift click), keyboard shortcuts (press `?`), undo, a trash, live updates, dark mode, accent colors and a mobile layout
- **Accounts** with passwords and invites, optional open sign-up, and single sign-on (OpenID Connect)

## Run it

With containers and PostgreSQL:

```sh
cp .env.example .env   # set POSTGRES_PASSWORD and WOBBO_PUBLIC_URL
docker compose up -d
```

Open <http://localhost:8080> and create the first account right away, as it
becomes the administrator. Invite others from the menu under your name.

To make it available to others, put a reverse proxy with HTTPS in front of port
8080. HTTPS is also what browsers require for opening the app offline. Don't
buffer responses for `/api/events`, which carries live updates.

`X-Forwarded-For` is used when the proxy is on the same machine or a
private network, to limit guessing passwords by address.

For something small, the container also runs by itself with SQLite:

```sh
docker build -t wobbo .
docker run -d -p 127.0.0.1:8080:8080 -v wobbo:/data wobbo
```

All settings are described in [`.env.example`](.env.example).

### Single sign-on with Authelia

Generate a secret with `authelia crypto hash generate pbkdf2 --random`, and add
a client to the Authelia configuration using its digest:

```yaml
identity_providers:
  oidc:
    clients:
      - client_id: wobbo
        client_name: Wobbo
        client_secret: '$pbkdf2-sha512$...'
        authorization_policy: one_factor
        require_pkce: true
        pkce_challenge_method: S256
        redirect_uris:
          - https://todo.example.com/api/auth/sso/callback
        scopes: [openid, profile, email, groups]
```

Then configure Wobbo with the secret itself:

```sh
WOBBO_PUBLIC_URL=https://todo.example.com
WOBBO_OIDC_ISSUER=https://auth.example.com
WOBBO_OIDC_CLIENT_ID=wobbo
WOBBO_OIDC_CLIENT_SECRET=...
WOBBO_OIDC_NAME=Authelia
```

Already have an account? Connect it under Settings. Other providers work the same
way. These settings decide who gets in, and how:

| Setting | What it does |
| --- | --- |
| `WOBBO_PASSWORD_LOGIN=false` | Only allow single sign-on. Let everyone connect their account first. |
| `WOBBO_OIDC_BUTTON=Sign in with Authelia` | Changes the text on the button. |
| `WOBBO_OIDC_AUTO_REDIRECT=true` | Skips the sign in page. Only without passwords. |
| `WOBBO_OIDC_AUTO_REGISTER=false` | New people need an invite. |
| `WOBBO_OIDC_ALLOWED_GROUPS=family,friends` | Only lets members of these groups in. |
| `WOBBO_OIDC_ADMIN_GROUPS=admins` | Members are administrator, others who sign in this way are not. |
| `WOBBO_OIDC_LOGOUT_URL=https://auth.example.com/logout` | Also signs out at the provider. |

Groups are checked when signing in, which people have to do again after
`WOBBO_SESSION_DAYS`. To lock someone out right away, disable their account under
*People and invites*. That also stops their API keys and calendar link, which
leaving a group doesn't. There are more options in [`.env.example`](.env.example).

### Offline use

Open the app once while online. From then on it opens without a connection, with
all open tasks, projects and comments. Changes are kept on the device, also when
you close the app, and are sent in order once the server can be reached.

- If others changed the same thing, the change that reaches the server last wins.
  This goes by field, so new dates don't undo a new name.
- New tasks for a project that is gone by then end up in your inbox.
- Changes that can't be saved are never dropped silently. You are told which one
  it was, and can copy what you wrote.
- Inviting people, changes to your account and signing in or out need a connection.
- Signing out removes everything from the device.

### Your own look
Below the theme and color in the settings, **Advanced** opens a dialog with more to choose, next to a preview: colors for the background, sidebar, tasks, text and accent, the font, text size, spacing, corners and how tasks in lists are set apart. The fonts come with the app, under the [Open Font License](web/public/fonts-license.txt). Start from a ready-made look, or paste one that someone shared as text.
Dark mode follows the colors for light mode until you choose its own, and the other way around. Everything else, such as lines and dialogs, follows from your colors. Text that would be hard to read is shown in a clearer shade.

### Plan my day
Open it with the sun on Today, or press `g` then `p`. It shows what is overdue, what is due today and a few suggestions, one at a time: do it today, tomorrow, another day, or let it go. Repeating tasks can skip a turn instead. Dots show how full the day gets next to what you usually finish, once there are two weeks of history. You end with a list to put in order, and Today keeps that order for the day.

Only your own tasks come up: those assigned to you, and unassigned ones in projects that you own. The suggestion on Today can be turned off in the settings.

### Waiting tasks and views

Hide a task until it matters: choose **Wait until…** in its menu, or type
`wait until monday` in its name. It can wait for a day, for another task in the
same project, or both, and comes back by itself. Each page mentions how many
tasks are waiting, and search still finds them. **Waiting** in the sidebar lists
all of them, and a task shows which others wait for it. A repeating task hides again
for as long before its next date. Anything that waits for a repeating task
comes back when that is completed once.

**View**, at the top of a page, sorts and groups tasks and shows those that wait.
This is personal, and the same on all of your devices.

### Import

Choose files under settings, *Your data*. You see what was found before anything
is added. These work:

- **ZIP**, a backup with a CSV file for every project
- **CSV**, a project with `TYPE`, `CONTENT`, `DESCRIPTION`, `PRIORITY`, `INDENT`,
  `DATE` and `DATE_LANG` columns
- **JSON**, an export of Wobbo, such as from another server

Dates have to be in English or like `2027-01-31`. Others are kept in the
description. People that tasks were assigned to are left out.

### The look of a project

The owner of a project can choose *Look…* in its menu, to give it a background,
a drawing or picture at the top, and an emoji. Everyone in the project sees it.
You can turn this off for yourself under settings.

Pictures are made smaller in the browser, which also removes details such as
where they were taken. They are stored in the database, so they are part of its
backups. Templates and exports have the look without the picture.

### Templates

Choose *Save as template* in the menu of a project or task to use it again later,
such as a packing list. Dates count from a day you pick, for example the day you
leave, and move along when you use the template for another day. Use one with the
button next to *Add task*, from the search or when adding a project, or under settings, *Templates*, where you can also change them.
There are a few examples to start from. Templates are personal, and are part of
the export but not of an import.

### Chores

- **Roughly every so often:** add `Clean the oven every ~2 weeks`, or `about every
  month`. The task stays out of the way at first. When it's about time, Today shows
  it under "Good time for", with when it was last done. It's never overdue, and
  doing it starts over from that day. About time is from a quarter of the period
  before its date, so three or four days for two weeks.
- **Taking turns:** open a task in a shared project, click the assignee and
  choose *Take turns*. If it doesn't repeat yet, you pick how often it should. Completing the task passes it on to the next person,
  whoever completed it. *Skip my turn* only passes it on.
- **Done for good:** *Complete forever*, in the menu of a repeating task, completes it
  without a next time.

### Guest links

The owner of a project can create links under *Share*, *Guest links* that work without an account. For each link you choose whether people can see, add, check off and change tasks, and delete those that are checked off, and whether those are shown at all. You find what they deleted in the trash. A link that only allows adding is a drop box, which reveals nothing that exists. Links can have a password and an expiry date, and can be turned off or changed later.

On a large screen, a guest can let the page fill it, with sections side by side. Their browser remembers that.

Guests never see who is in a project, comments, or anything in other projects. A link stops working when the project is archived or deleted, or when the account of its owner is disabled. Tasks that guests add say so, and what they check off doesn't count in anyone's statistics. Someone who is signed in to the same browser does things under their account instead, unless they choose another name. The link still decides on what they can do. Use HTTPS, as anyone who can read along would learn the link.

### Wall display

Turn a tablet in the kitchen into an overview of who does what today. Create a display under *Settings → Your data* and open its link on the screen. It shows what is overdue, what is for today and the days ahead, for the projects you choose. Columns can stand for people, projects, labels or priorities, or everything can be in one list. A display can also be limited to tasks with one of the labels you choose. The screen then gets nothing about other tasks. It can't change anything, follows along live, and recovers by itself when the server or wifi was gone. Anyone who has the link can see these tasks.

Browsers only let the page keep the screen on with HTTPS. Otherwise, change that in the settings of the tablet.

### Activity

*Activity*, at the bottom of a task, shows who added, changed and completed it, and
when. *Activity* in the menu under your name has that for all your projects, and
in the menu of a project for just that one. Edits that follow each other are
shown as one, and undoing something right away leaves nothing behind.

You only see what happened in projects that you are a member of. It's kept for a
year, and goes away with tasks that are deleted for good. For tasks from before
this existed, it starts with what was known: when they were added, commented on
and completed.

### Reminders and calendar

Turn on reminders in the settings of every device that should give them. They
are for tasks with a time, and only work while Wobbo is open. Browsers need
HTTPS to show them as notifications, otherwise they show up inside the app.

The calendar feed is a link for apps that can subscribe to a calendar. Anyone
with the link can see your tasks with a date, so create a new one if it leaks.
Most apps check for changes every few hours.

### API

Create a key under settings, *API*. A key can only add tasks, read, or read and
write. It can also be limited to certain projects, and expire.

```sh
curl https://todo.example.com/api/v1/tasks \
  -H "Authorization: Bearer $KEY" \
  --json '{"content": "Water the plants tomorrow at 9:00 p2 @home"}'
```

Dates, repeats, priorities, labels and such in `content` are recognized, as in the
app. Use `title` instead of `content` to keep the text exactly as it is.

Your server has the OpenAPI specification at `/api/v1/openapi.json`, also found in
[`docs/openapi.json`](docs/openapi.json). Version 1 stays compatible. Other paths
under `/api` are for the web interface, and can change at any time.

### Webhooks

Under settings, *API*, you can add addresses that get a request when a task is
added, changed, completed, reopened, deleted or assigned, or when someone comments.
Pick the events and projects, and press *Send a test* to see if it arrives.

```json
{ "version": 1, "id": "…", "type": "task.completed", "timestamp": "2027-01-31T08:15:00.000Z",
  "user": { "id": "…", "name": "Anna" }, "project": { "id": "…", "name": "Home" },
  "task": { "id": "…", "content": "Empty the dryer", … },
  "changes": { "completed_at": { "from": null, "to": "2027-01-31T08:15:00.000Z" } } }
```

- Tasks look the same as in the API. The OpenAPI specification describes everything.
- When there is no answer, it is tried again for about a day. Events stay in order,
  and can arrive twice with the same `id`. The settings show recent deliveries.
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
`WOBBO_WEBHOOKS`, see [`.env.example`](.env.example).

**Home Assistant** can react to your tasks. Add a webhook for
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

### Administration

Administrators have their own pages, in the menu under their name:

- **Overview**: how much there is and happens, and things worth a look, such as a
  missing backup. It shows numbers, never what is in tasks.
- **People**: invites and accounts. Sign someone out, disable an account, or delete
  one that is disabled. Shared projects then go to someone else in them.
- **Settings**: name, announcement, open sign-up, guest links, webhooks, default
  theme and color, limits, and how long history is kept. These are stored in the
  database. The environment variables are what they start out as.
- **Maintenance**: close the server for everyone else, run jobs, and make backups.
- **Log**: what administrators did.

During maintenance the server answers with status 503, except for `/healthz`. Apps
keep what people change on their device, and send it once the server is open. From
the command line this is `wobbo maintenance on "Back at noon"` and
`wobbo maintenance off`, also while the server is running.

### Maintenance

- **Backup**: for SQLite, administrators can turn on automatic backups. They go to
  `backups` next to the database, or `WOBBO_BACKUP_DIR`. Copy them elsewhere too.
  Or run `wobbo backup backup.db`, also while the server is running. Use `pg_dump` for PostgreSQL.
- **Export**: everyone can download their own data as JSON, under settings, and import it elsewhere.
- **Upgrade**: make a backup first. The database is migrated when the server
  starts, and an older version can't use it after that.
- **Forgotten password**: administrators can create a reset link. Locked out
  yourself? Run `wobbo reset-password you@example.com` on the server.
- **No administrator left?** Run `wobbo make-admin you@example.com` on the server.
- **Guessing passwords** is limited. Failed attempts are logged as `failed to sign in
  as … from …`, for tools such as fail2ban.
- Put a reverse proxy in front when it's open to the internet. It adds HTTPS, and
  shields the server from connections that are slow on purpose.
- Run a single instance. Live updates don't reach users on another one.

## Development

You need Rust and Node.js. This runs the server with SQLite, and the web
interface with hot reloading on <http://localhost:5173>:

```sh
(cd web && npm install && npm run build)
cargo run
cd web && npm run dev
```

`cargo build --release` puts everything in one binary, including the web
interface from `web/dist`, so run `npm run build` first.

```sh
cargo test
TEST_DATABASE_URL=postgres://user:password@localhost/db cargo test
(cd web && npm run check && npm test)
```

The browser tests start a server of their own for each test, using what was built
last:

```sh
(cd web && npm run build) && cargo build
cd web && npx playwright install chromium firefox webkit
npm run test:browser -- --project=chromium
```

How it fits together:

- `src/` is the server, using Axum and sqlx. Queries and `migrations/` stick to
  the SQL that PostgreSQL and SQLite share, so there is one version of each.
- `web/` is the interface, using Svelte. It loads all open tasks at once and
  filters them locally.
- Changes are made in `web/src/lib/actions.ts`, which applies them locally and
  puts them in a queue. `web/src/lib/sync.svelte.ts` sends the queue and loads the
  result. Changes may arrive late or twice, so the server has to handle that.
- `src/api.rs` is the public API. `tests/public_api.rs` checks every response against
  `docs/openapi.json`, so change them together, and only in compatible ways.
- Recurrence is calculated in `src/recurrence.rs`, and predicted while offline by
  `web/src/lib/recurrence.ts`. Both are tested with `tests/recurrence.json`. Typed text is understood by
  `web/src/lib/quickadd.ts` and `src/quickadd.rs`, tested with `tests/quickadd.json`.
- Handlers that write start with `app.write()`, which lets one change run at a time.
  That keeps read, check and write together on PostgreSQL too.
- Triggers notice every change to a task, for webhooks. `src/changes.rs` turns those into events when
  the transaction of `app.write()` commits, so code that changes tasks doesn't have to do anything.
- Dates and times have no timezone: 9:00 is 9:00 wherever you are.
