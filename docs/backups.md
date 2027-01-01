# Backups

A backup is made every day, and the last 7 are kept. It is a single file with everything: accounts, tasks,
pictures and settings. That goes for PostgreSQL as well as SQLite. Nobody has to wait while it's made with
PostgreSQL. With SQLite the server answers once it's done, which is a moment for most. Keep your `.env` file
and `compose.yaml` too, as those aren't in it.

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

A backup is always an SQLite database, so how to put it back depends on what the server uses.
These examples use the backup `backup-wobbo-20270131-030000.db`. This shows which there are:

```sh
docker compose exec wobbo ls -l /data/backups
```

Everyone's changes since the backup are gone afterwards. Apps that still have changes from
while they were offline send those later.

### PostgreSQL with compose

`copy-database` only writes to an empty database. So this gives the current one another name,
and makes a new one:

```sh
docker compose stop wobbo
docker compose exec db psql -U wobbo postgres \
  -c 'ALTER DATABASE wobbo RENAME TO wobbo_old' -c 'CREATE DATABASE wobbo'
docker compose run --rm wobbo sh -c \
  'wobbo copy-database sqlite:///data/backups/backup-wobbo-20270131-030000.db "$WOBBO_DATABASE_URL"'
docker compose up -d
```

Sign in to see if all is well, and then delete the old one:

```sh
docker compose exec db psql -U wobbo postgres -c 'DROP DATABASE wobbo_old'
```

To use a backup that you kept elsewhere, for example on a new machine, first start an empty
server as in [Set up a server](server.md#with-containers-and-postgresql). Then put the file in the volume, and
do the same as above:

```sh
docker compose exec -T wobbo sh -c 'cat > /data/backups/old.db' < wobbo-backups/old.db
```

### PostgreSQL without containers

Stop the server, and run these as the user and in the directory of the server:

```sh
psql -h localhost -U wobbo postgres \
  -c 'ALTER DATABASE wobbo RENAME TO wobbo_old' -c 'CREATE DATABASE wobbo'
wobbo copy-database sqlite://backups/backup-wobbo-20270131-030000.db \
  postgres://wobbo:password@localhost/wobbo
```

The user of the database needs the right to create one for this. Otherwise do the first as `postgres`, and
add `OWNER wobbo` after `CREATE DATABASE wobbo`.

### SQLite

1. Stop the server.
2. Move `wobbo.db` out of the way, along with `wobbo.db-wal` and `wobbo.db-shm`
   if those exist. They belong to the old database, and would damage the new one. Leave `wobbo.db.key` where it is,
   as it decrypts the keys of other apps.
3. Copy the backup to `wobbo.db`, owned by the user that runs the server.
4. Start the server.

With the container from [Set up a server](server.md#with-one-container-and-sqlite):

```sh
docker stop wobbo
docker run --rm -v wobbo:/data docker.io/timvisee/wobbo sh -c '
  mkdir -p old && mv wobbo.db old/
  for file in wobbo.db-wal wobbo.db-shm; do [ ! -e $file ] || mv $file old/; done
  cp backups/backup-wobbo-20270131-030000.db wobbo.db'
docker start wobbo
```

### After an upgrade

A backup from an older version works too, as it's upgraded on the way. To go back to the
older version itself, put back a backup from before the upgrade with that version.

## Try it

A backup is only worth something if it works. Put one back on another machine now
and then, and see if you can sign in.

## Good to know

- Don't copy the file of an SQLite database itself while the server runs, as the copy can be broken.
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
