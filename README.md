<div align="center">

<img src="web/public/icon.svg" width="88" alt="">

# Wobbo

A todo app for yourself, your household or your team, that you host yourself.

[Features](docs/features.md) · [Screenshots](docs/screenshots.md) · [Set up a server](docs/server.md) · [API](docs/api.md) · [All documentation](docs/README.md)

</div>

![A trip as a board](docs/images/board.png)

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
- **[Wall display](docs/features.md#wall-display)** for a tablet in the kitchen, with who does what today.
- **[Works offline](docs/offline.md)**, and catches up by itself.
- **Connects** to other things with an [API](docs/api.md), [webhooks](docs/webhooks.md) and a calendar feed.
- **Yours**: one program, PostgreSQL or SQLite, [single sign-on](docs/single-sign-on.md), daily [backups](docs/backups.md), import and export.

| | |
| --- | --- |
| ![Today](docs/images/today.png) | ![Plan my day](docs/images/plan.png) |
| ![Wall display](docs/images/wall.png) | ![Dark](docs/images/dark.png) |

There are [more screenshots](docs/screenshots.md).

## Try it

With examples to play with, in a container that is gone when you stop it:

```sh
docker build -t wobbo .
docker run --rm -p 127.0.0.1:8080:8080 wobbo sh -c 'wobbo demo && wobbo'
```

It prints three accounts. Open <http://localhost:8080> and sign in with one of them.

## Run it

```sh
cp .env.example .env   # set POSTGRES_PASSWORD and WOBBO_PUBLIC_URL
docker compose up -d
```

Open <http://localhost:8080> and create the first account right away, as it becomes the
administrator. [Set up a server](docs/server.md) explains HTTPS, running it without
containers, and upgrades.

## Work on it

The server is written in Rust, and the web interface in Svelte.

```sh
(cd web && npm install && npm run build)
cargo run
```

See [Development](docs/development.md) and [How it works](docs/how-it-works.md).
