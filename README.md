# Wobbo

A todo app for yourself, your household or your team, that you host yourself.

- **Projects** shown as a list or board, with sections, colors, favorites and an archive
- **Tasks** with dates, times, repeating schedules, priorities, labels, subtasks and comments
- **Quick add** that understands what you type: `Pay rent every 1st 9:00 #Home @money p1`
- **Sharing** of projects by email address or invite link, and assigning tasks to people
- **Views** for today, the coming weeks, labels and what is assigned to you
- Drag and drop, keyboard shortcuts (press `?`), undo, live updates, dark mode and a mobile layout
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
8080. Don't buffer responses for `/api/events`, which carries live updates.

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
        scopes: [openid, profile, email]
```

Then configure Wobbo with the secret itself:

```sh
WOBBO_PUBLIC_URL=https://todo.example.com
WOBBO_OIDC_ISSUER=https://auth.example.com
WOBBO_OIDC_CLIENT_ID=wobbo
WOBBO_OIDC_CLIENT_SECRET=...
WOBBO_OIDC_NAME=Authelia
```

Already have an account? Connect it under Settings. Once everyone has, you can
turn passwords off with `WOBBO_PASSWORD_LOGIN=false`. Other providers work the
same way.

### Maintenance

- **Backup**: use `pg_dump` for PostgreSQL. For SQLite, stop the server and copy the file.
- **Upgrade**: the database is migrated when the server starts.
- **Forgotten password**: administrators can create a reset link. Locked out
  yourself? Run `wobbo reset-password you@example.com` on the server.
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
cd web && npm run check && npm test
```

How it fits together:

- `src/` is the server, using Axum and sqlx. Queries and `migrations/` stick to
  the SQL that PostgreSQL and SQLite share, so there is one version of each.
- `web/` is the interface, using Svelte. It loads all open tasks at once and
  filters them locally. Changes show immediately and are then sent to the server.
- Recurrence is calculated in `src/recurrence.rs`. Typed text is understood by
  `web/src/lib/quickadd.ts`.
- Dates and times have no timezone: 9:00 is 9:00 wherever you are.
