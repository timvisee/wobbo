# Configuration

Settings are environment variables, or lines in a file called `.env` in the directory
that the server runs in. All of them are optional. For secrets you can also set
`<NAME>_FILE` to a file with the value.

| Setting | Default | What it does |
| --- | --- | --- |
| `WOBBO_PUBLIC_URL` | `http://localhost:8080` | Where people reach the server. Cookies are limited to HTTPS when it starts with `https://`. |
| `WOBBO_LISTEN` | `127.0.0.1:8080` | Address and port to listen on. |
| `WOBBO_DATABASE_URL` | `sqlite://wobbo.db?mode=rwc` | Or `postgres://user:password@host/database`. |
| `WOBBO_BACKUP_DIR` | `backups` next to the database | Where [backups](backups.md) go, only for SQLite. |
| `WOBBO_OPEN_SIGNUP` | `false` | Let anyone create an account. |
| `WOBBO_PASSWORD_LOGIN` | `true` | Allow signing in with a password. |
| `WOBBO_SESSION_DAYS` | `90` | Days that people stay signed in. |
| `WOBBO_WEBHOOKS` | `admins` | Who can send [webhooks](webhooks.md) to addresses on the network of the server: `admins`, `everyone`, or `public` for nobody. Use `off` to have no webhooks. |
| `WOBBO_OIDC_…` | | See [Single sign-on](single-sign-on.md). |
| `RUST_LOG` | `info` | How much to log, such as `debug` or `warn`. |

[`.env.example`](../.env.example) describes them all in more detail.

Administrators can change some of these while the server runs, under
*Administration, Settings*: open sign-up, how long people stay signed in, and webhooks. What they choose
there counts from then on. The name of the server, an announcement, a text for the sign-in page,
default colors and limits can only be set there.
