# Configuration

Settings are environment variables, or lines in a file called `.env` in the directory
that the server runs in. With containers they go under `environment` in `compose.yaml`, or in `-e` with
`docker run`. The `.env` file next to `compose.yaml` is only for filling in what is written as `${NAME}` there.
All of them are optional. For secrets you can also set
`<NAME>_FILE` to a file with the value, which then counts.

In `.env`, put values with spaces or any of `$`, `#`, `"` and `\` in single quotes, such as
`WOBBO_SMTP_PASSWORD='abc$def'`. Without those, `$` starts the name of another variable and the
password is cut off. In `compose.yaml`, write `$$` for a `$`.

The server doesn't start with a wrong value, and warns in the log about settings that don't exist.

| Setting | Default | What it does |
| --- | --- | --- |
| `WOBBO_PUBLIC_URL` | `http://localhost` with the port of `WOBBO_LISTEN` | Where people reach the server, without a path. Cookies are limited to HTTPS when it starts with `https://`. |
| `WOBBO_LISTEN` | `127.0.0.1:8080` | Address and port to listen on. |
| `WOBBO_DATABASE_URL` | `sqlite://wobbo.db?mode=rwc` | Or `postgres://user:password@host/database`. Special characters in the password are percent-encoded, such as `%40` for `@`. |
| `WOBBO_BACKUP_DIR` | `backups` | Where [backups](backups.md) go. The default is next to an SQLite database, or in the directory that the server runs in with PostgreSQL. |
| `WOBBO_CACHE_DIR` | `cache` | Where pictures of links for [guests](features.md#guest-links), walls and invites are kept, for about an hour. The default is next to an SQLite database, or in the directory that the server runs in with PostgreSQL. You can delete it at any time. |
| `WOBBO_OPEN_SIGNUP` | `false` | Let anyone create an account. |
| `WOBBO_VERIFY_EMAIL` | `false` | Let people [confirm their email address](email.md#confirm-email-addresses) for a new account, and when they change it. Does nothing without a mail server. |
| `WOBBO_PASSWORD_LOGIN` | `true` | Allow signing in with a password. |
| `WOBBO_SESSION_DAYS` | `90` | Days that people stay signed in. |
| `WOBBO_WEBHOOKS` | `admins` | Who can send [webhooks](webhooks.md) to addresses on the network of the server: `admins`, `everyone`, or `public` for nobody. Use `off` to have no webhooks. The same goes for [notifications](features.md#reminders-and-calendar) through ntfy and browsers, so `off` turns those off too. Reminders by email keep working. It also decides who can sync with or import from another Wobbo on that network, which nobody can with `public` or `off`. |
| `WOBBO_TRUSTED_PROXIES` | `private` | Who can tell with `X-Forwarded-For` where a request comes from: `private` for any private address, `none`, or the addresses and networks of your proxies, such as `172.18.0.2, 10.1.0.0/16`. See [Security](security.md#what-you-have-to-do). |
| `WOBBO_SECRET_KEY` | | Encrypts the keys of people who [keep in sync with another app](features.md#keep-in-sync-with-another-app). At least 16 characters. With SQLite you can leave it out, a file next to the database is used then. |
| `WOBBO_METRICS_TOKEN` | | Turns on [`/metrics`](server.md#monitoring), for who has this token. |
| `WOBBO_DEMO`, `WOBBO_DEMO_…` and `WOBBO_HIDE_SIGN_IN` | | Let visitors open an account for a day. See [Demo mode](demo.md). |
| `WOBBO_OIDC_…` | | See [Single sign-on](single-sign-on.md). |
| `WOBBO_SMTP_…` | | See [Email](email.md). |
| `RUST_LOG` | `info` | How much to log, such as `debug` or `warn`. |

[`.env.example`](../.env.example) describes them all in more detail.

Administrators can change some of these while the server runs, under
*Administration, Settings*: open sign-up, confirming email addresses, how long people stay signed in, and webhooks. What they choose
there replaces the value from here. A shorter time to stay signed in also applies to devices that are signed in already. The name of the server, an announcement, a text and a back link for the sign-in page,
default colors and limits can only be set there.
