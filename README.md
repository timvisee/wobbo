<div align="center">

<a href="https://wobbo.app/"><picture><source media="(prefers-color-scheme: dark)" srcset="design/logo/wobbo-dark.svg"><img src="design/logo/wobbo-light.svg" width="420" alt="Wobbo"></picture></a>

A todo app for yourself, your household or your team, that you host yourself.

**[Try the demo](https://demo.wobbo.app/)** · [Look around](https://wobbo.app/tour/) · [Features](docs/features.md) · [Screenshots](docs/screenshots.md) · [Set up a server](docs/server.md) · [API](docs/api.md) · [All documentation](docs/README.md)

</div>

> [!NOTE]
> Wobbo is still in development. Things may break until the first stable version, so keep backups.

<a href="https://wobbo.app/tour/#workshop"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/dark.png"><img src="docs/images/board.png" alt="A trip as a board"></picture></a>

Wobbo keeps your tasks on your own server, and works on your computer and phone,
with or without a connection. It's made to be calm: it helps you decide what to do today,
and stays out of the way otherwise.

## What it does

- **Type it like you say it.** `Pay rent every 1st 9:00 #Home @money p1` becomes a task
  with a date, repeat, project, label and priority.
- **Lists and boards**, with sections, subtasks, labels, comments, and drag and drop.
- **[Plan my day](docs/features.md#plan-my-day)** goes through your tasks one at a time, until the day is doable.
- **[Chores](docs/features.md#chores)** that people take turns with, or that come back *about* every two weeks
  and are never overdue.
- **[Tasks that wait](docs/features.md#waiting-tasks-and-views)** for a day or another task, and stay out of sight until then.
- **[Share](docs/features.md#sharing)** projects with others, or give out a [guest link](docs/features.md#guest-links) that works without an account.
- **[Wall display](docs/features.md#wall-display)** for a tablet in the kitchen, showing who does what today.
- **[Reminders](docs/features.md#reminders-and-calendar)** on your phone or computer, also when the app is closed, or by email.
- **[Works offline](docs/offline.md)**, and catches up by itself.
- **[Android app](docs/android.md)**, in beta, and a first version of an **[iPhone app](docs/ios.md)**.
- **Connects** to other things with an [API](docs/api.md), [webhooks](docs/webhooks.md) and a calendar feed.
- **Yours**: one program, PostgreSQL or SQLite, [single sign-on](docs/single-sign-on.md), [two-step sign-in](docs/features.md#two-step-sign-in), daily [backups](docs/backups.md), import and export.

| | |
| --- | --- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/today-dark.png"><img src="docs/images/today.png" alt="Today"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/plan-dark.png"><img src="docs/images/plan.png" alt="Plan my day"></picture> |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/wall-dark.png"><img src="docs/images/wall.png" alt="Wall display"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/list-dark.png"><img src="docs/images/list.png" alt="A project as a list"></picture> |

There are [more screenshots](docs/screenshots.md).

## Try it

The quickest way is the **[demo](https://demo.wobbo.app/)**. Open an account with one click, without signing up. It has examples
in it, and is deleted after a day.

Or run it on your own computer:

```sh
docker run --rm -it -p 127.0.0.1:8080:8080 timvisee/wobbo
```

Open <http://localhost:8080> and create an account.

**Nothing is kept:** everything you add is gone once you stop the container. See [Run it](#run-it) to
set it up for real.

To look around with examples instead, load the demo data first. This prints three accounts to sign in with:

```sh
docker run --rm -it -p 127.0.0.1:8080:8080 timvisee/wobbo sh -c 'wobbo demo && exec wobbo'
```

## Run it

You need Docker with Compose. Save [`compose.yaml`](compose.yaml) in a new directory. It runs Wobbo with a PostgreSQL database, keeps
everything in volumes, and makes a [backup](docs/backups.md) every day. Then choose a password for the database, and start both:

```sh
echo "POSTGRES_PASSWORD=$(openssl rand -hex 24)" > .env
docker compose up -d
```

Open <http://localhost:8080> and create the first account right away, as it becomes the
administrator. [Set up a server](docs/server.md) explains HTTPS, running it without
containers, and upgrades.

## Work on it

The server is written in Rust, and the web interface in Svelte. With Rust and Node.js installed, this runs it
on <http://localhost:8080>:

```sh
(cd web && npm install && npm run build)
cargo run
```

See [Development](docs/development.md) and [How it works](docs/how-it-works.md).

## License

Wobbo is open source under the [GNU Affero General Public License, version 3](LICENSE). You can use, change and
share it. When you offer a changed version to others, also as a service, share the code of your changes
under the same license. The fonts have [their own license](web/public/fonts-license.txt).
