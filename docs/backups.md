# Backups

A backup is made every day, and the last 7 are kept. It is a single file with everything: accounts, tasks,
pictures and settings. That goes for PostgreSQL as well as SQLite. Nobody has to wait while it's made, except with
[SQLite on a network drive](#good-to-know). Keep your `.env` file and `compose.yaml` too, as those aren't in it.

| Server | Where backups are |
| --- | --- |
| With `compose.yaml` | `/data/backups` in the volume `data` |
| One container with SQLite | `/data/backups` in the volume `wobbo` |
| Without containers, SQLite | `backups` next to the database |
| Without containers, PostgreSQL | `backups` in the directory that the server runs in |

Use `WOBBO_BACKUP_DIR` for another place. Administrators can change how often and how many,
make one right away, and download them under *Administration, Maintenance*. The overview there
tells when one fails, which is tried again every hour.

**They are on the same machine as the database, so copy them elsewhere too.**

```sh
docker compose cp wobbo:/data/backups ./wobbo-backups   # with compose
docker cp wobbo:/data/backups ./wobbo-backups           # with a single container
```

To save one in a file that you choose, also while the server is running:

```sh
docker compose exec wobbo wobbo backup /data/backups/extra.db   # with compose
docker exec wobbo wobbo backup /data/backups/extra.db           # with a single container
```

Without containers, run it as the user of the server and in its directory, where it finds the
database and settings. That user must be allowed to write to the place of the backup:

```sh
sudo -u wobbo sh -c 'cd /var/lib/wobbo && wobbo backup backups/extra.db'
```

Those with a name of your own are never deleted, and aren't in the list of the administration pages.

## Put one back

Choose *Restore…* next to a backup under *Administration, Maintenance*. It shows what is in the backup, and asks for your
password. It also warns you when your account isn't an administrator in that backup, as you couldn't look after the
server after that.

`wobbo restore` does the same from the command line, for when you can't sign in or the backup is in another file. Both work
with PostgreSQL and SQLite, while the server runs. This shows which backups there are, and puts one back:

```sh
docker compose exec wobbo ls -l /data/backups
docker compose exec wobbo wobbo restore backup-wobbo-20270131-030000.db
```

With a single container, use `docker exec -it wobbo` instead of `docker compose exec wobbo`. Without containers, run it as the
user and in the directory of the server:

```sh
sudo -u wobbo sh -c 'cd /var/lib/wobbo && wobbo restore backup-wobbo-20270131-030000.db'
```

It tells what is in the backup and asks whether to go on, unless you add `--yes`. Both ways do this:

- A new backup of the current state is always made first, as `before-restore-….db` next to the other backups. Nobody can
  change anything from then until it's done, so nothing is missing in it. If it can't be made, nothing is restored.
- To undo it, restore that backup. It's on the same page under *Made before restoring*, and isn't deleted automatically.
- Everything is replaced at once. If something goes wrong, nothing changes.
- Everyone's changes since the backup are gone. Apps that still have changes from while they were offline send those
  later.
- Accounts, passwords and API keys are those of the backup too. Who signed in after it has to do that again.
- Settings for administrators are those of the backup as well, such as whether the server is closed for maintenance.

A backup from an older version works too, as it's upgraded on the way.

### On a new machine

Start an empty server as in [Set up a server](server.md). Put the backup in its volume, and restore it:

```sh
docker compose exec -T wobbo sh -c 'cat > /data/backups/old.db' < wobbo-backups/old.db
docker compose exec wobbo wobbo restore old.db
```

If `/data/backups` isn't there yet, create it first with `docker compose exec wobbo mkdir -p /data/backups`.

### When the database is broken

`wobbo restore` needs a database that opens. If yours doesn't, start with an empty one:

- **PostgreSQL:** stop the server, give the database another name and create a new one. With compose:

  ```sh
  docker compose stop wobbo
  docker compose exec db psql -U wobbo postgres \
    -c 'ALTER DATABASE wobbo RENAME TO wobbo_old' -c 'CREATE DATABASE wobbo'
  docker compose up -d
  ```

- **SQLite:** stop the server and move `wobbo.db` out of the way, along with `wobbo.db-wal` and `wobbo.db-shm` if those
  exist. They belong to the old database, and would damage a new one. Leave `wobbo.db.key` where it is, as it decrypts the
  keys of other apps. Then start the server. With a single container:

  ```sh
  docker stop wobbo
  docker run --rm -v wobbo:/data docker.io/timvisee/wobbo \
    sh -c 'mkdir -p /data/old && mv /data/wobbo.db /data/wobbo.db-* /data/old/'
  docker start wobbo
  ```

  It's fine if it says that there is no `wobbo.db-*`.

Backups from before the new database are kept, however many there are. Version 0.1.2 and older delete all but the last 7
as soon as they start, so copy them elsewhere first when you start one of those.

Then restore the backup as above. Do the same to go back to an older version of Wobbo: start that one with an empty
database, and restore a backup from before the upgrade.

## Try it

A backup is only worth something if it works. Put one back on another machine now
and then, and see if you can sign in.

## Good to know

- Don't copy the file of an SQLite database itself while the server runs. The latest changes are in `wobbo.db-wal` next to
  it, so the copy is incomplete or broken. Backups do have those changes, in a single file.
- With SQLite on a network drive, such as NFS or SMB, everyone waits while a backup is made. Keep the database on a disk of
  the server if you can.
- Servers can share a backup directory if their databases have different names.
- The files are only readable by the user of the server. They have everything of everyone in them,
  so be careful where you put copies.
- Backups don't have the secret that encrypts keys of other apps: the `.key` file next to an SQLite database, or
  `WOBBO_SECRET_KEY`. Without it everything works, but people who [keep in sync](features.md#keep-in-sync-with-another-app)
  have to enter their key again.
- For PostgreSQL, `pg_dump` works as well: `docker compose exec -T db pg_dump -U wobbo -Fc wobbo > wobbo.dump`.

## Only your own data

Everyone can download what they have themselves under *Settings, Your data*, and import that on
another server. This doesn't replace a backup: it has no accounts or activity,
and only what that person can see.
