# Administration

Administrators have their own pages, in the menu under their name:

- **Overview**: how much there is and happens, and things worth a look, such as a
  missing backup. It shows numbers, never what is in tasks.
- **People**: invites and accounts. Sign someone out, disable an account, or delete
  one that is disabled. Shared projects then go to someone else in them. Undo is in
  the message after disabling someone or changing who is an administrator.
- **Settings**: name, announcement, open sign-up, guest links, webhooks, default
  theme and color, limits, and how long history is kept. These are stored in the
  database. The environment variables are what they start out as.
- **Maintenance**: close the server for everyone else, run jobs, and make backups.
- **Audit log**: who signed in or failed to, who shared what with whom, access for
  apps, exports, and what administrators did, with addresses. Kept for a year.

There is no special mode for many people. Lists come in parts, updates for everyone
are spread out, and numbers that take long to count are kept for a while. Use
PostgreSQL from about a thousand accounts, as SQLite does one thing at a time.


## Maintenance mode

Under *Administration, Maintenance* you can close the server for everyone but
administrators, with a message. From the command line, also while the server is running:

```sh
wobbo maintenance on "Back at noon"
wobbo maintenance off
```

The server then answers with status 503, except for `/healthz`. Apps keep what
people change on their device, and send it once the server is open.

## Locked out

- **Someone forgot their password:** with [email](email.md) set up they can ask for a link on the
  sign-in page. Otherwise create a link for them under *Administration, People*.
- **You did:** run `wobbo reset-password you@example.com` on the server, and open the
  link that it prints.
- **There is no administrator left:** run `wobbo make-admin you@example.com`.

With compose, put `docker compose exec wobbo` in front, or `docker exec wobbo` with a
single container. [With systemd](server.md#without-containers), run it as the user of the server.

## Guessing passwords

This is limited by address and account. Failed attempts are logged as `failed to sign
in as … from …`, for tools such as fail2ban. They are in the audit log too.

## All commands

```
Usage: wobbo [command]

Commands:
  serve                   Run the server (default)
  reset-password <email>  Print a link to choose a new password
  make-admin <email>      Make someone administrator, and enable their account
  maintenance on [message], maintenance off
                          Close the server for everyone but administrators
  demo [password]         Fill an empty database with examples to try things out
  backup <file>           Copy an SQLite database to a new file

Configuration is read from environment variables and .env, see .env.example.
```
