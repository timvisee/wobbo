# Administration

Administrators have their own pages, in the menu under their name:

- **Overview**: whether the server is fine, and what to do when it isn't. It looks at
  the last backup, HTTPS, whether `WOBBO_PUBLIC_URL` is the address you opened, room on
  the disk of the backups, and of the database with SQLite, and whether the last email was sent. Below that is how much there is
  and happens. It shows numbers, never what is in tasks.
- **People**: invites and accounts. Sign someone out, disable an account, or delete
  one that is disabled. Shared projects then go to someone else in them. Undo is in
  the message after disabling someone or changing who is an administrator.
- **Settings**: name, announcement, open sign-up, guest links, syncing with other apps, webhooks, default
  theme and color, limits, how many wrong passwords and requests to allow, how long people stay signed in, and how long history is kept. These are stored in the
  database. The environment variables are what they start out as.
- **Maintenance**: backups and [going back to one](backups.md#put-one-back), a test for email, jobs that you can also start yourself, such as cleaning up or syncing
  all accounts with other apps right away, and closing the server for everyone else.
- **Audit log**: who signed in or failed to, who shared what with whom, access for
  apps, exports, and what administrators did, with addresses. Kept for a year.

## When something fails

Administrators get a notification in the app and on their devices when something on the server needs attention, and an
email as well. Another email follows when it's solved. While it lasts they hear about it again every three days,
except about webhooks. This is about:

- a backup or clean-up that failed. These are tried again every hour,
- a disk with less than 500 MB left, or less than twice the size of the database,
- emails that can't be sent, after three failures in a row,
- five or more errors of the server within an hour, of which the details are in its log,
- 100 or more failed attempts to sign in within an hour,
- webhooks that were turned off as they kept failing.

Notifications can't be turned off. Emails are sent once [email is set up](email.md). Under *Administration, Settings* you can
turn those off, or have them sent to another address. The same problems are shown at the top of the app to administrators, also
without a mail server. Nothing is checked during maintenance.

The overview also checks how the server is set up, such as whether it has HTTPS, email, backups, and the
[secret](configuration.md) that keeping in sync with other apps needs on PostgreSQL.

This can't tell you that the server itself is down. Have something else check `/healthz` for that.

## Many people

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
people change on their device, and send it once the server is open. No daily backups are made meanwhile, and
nobody is warned about problems. *Run now* still makes one.

## Locked out

- **Someone forgot their password:** with [email](email.md) set up they can ask for a link on the
  sign-in page. Otherwise create a link for them under *Administration, People*, which works once, for a day.
  When it no longer works, the page says so right away.
- **You did:** run `wobbo reset-password you@example.com` on the server, and open the
  link that it prints.
- **Someone lost their phone:** with [two-step sign-in](features.md#two-step-sign-in) they can use a backup
  code. Lost those too? Turn it off for them under *Administration, People*, once you're sure that it's them.
- **You lost yours:** run `wobbo clear-two-step you@example.com`.
- **There is no administrator left:** run `wobbo make-admin you@example.com`.

With compose, put `docker compose exec wobbo` in front, or `docker exec wobbo` with a
single container. [With systemd](server.md#without-containers), run it as the user of the server.

## Guessing passwords

This is limited by address and account. Failed attempts are logged as `failed to sign
in as … from …`, for tools such as fail2ban. They are in the audit log too. After five wrong codes for
two-step sign-in, that account has to wait a few minutes.

## All commands

```
Usage: wobbo [command]

Commands:
  serve                   Run the server (default)
  reset-password <email>  Print a link to choose a new password
  clear-two-step <email>  Let someone sign in with only their password again
  make-admin <email>      Make someone administrator, and enable their account
  maintenance on [message], maintenance off
                          Close the server for everyone but administrators
  demo [password]         Fill an empty database with examples to try things out
  backup <file>           Save a copy of everything in a new file, also while the
                          server runs. This is an SQLite database
  restore <file> [--yes]  Replace everything by what is in a backup, also while the
                          server runs. Keeps a copy of what was there. Backups
                          that the server made go by their name too
  copy-database <from> <to>
                          Copy everything to an empty database, to change
                          between SQLite and PostgreSQL.
                          Takes addresses, such as sqlite://backup.db
  version                 Show the version
  help                    Show this

Configuration is read from environment variables and .env, see .env.example.
```
