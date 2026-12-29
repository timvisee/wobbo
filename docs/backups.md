# Backups

Everything is in the database, including pictures. Keep your `.env` file as well.

## SQLite

A backup is made every day, and the last 7 are kept. They are in `backups` next to
the database, or in `WOBBO_BACKUP_DIR`. Administrators can change how often and how
many under *Administration, Settings*, and make or download one under *Maintenance*.

**They are on the same disk as the database, so copy them elsewhere too.**

To make one yourself, also while the server is running:

```sh
wobbo backup /somewhere/else/wobbo.db
docker exec wobbo wobbo backup /data/backups/extra.db   # with a container
docker cp wobbo:/data/backups ./wobbo-backups           # get them out of it
```

Don't copy the database file itself while the server runs, as the copy can be broken.

Servers can share a backup directory if the files of their databases have
different names.

### Put one back

1. Stop the server.
2. Move `wobbo.db` out of the way, along with `wobbo.db-wal` and `wobbo.db-shm`
   if those exist. They belong to the old database, and would damage the new one.
3. Copy the backup to `wobbo.db`, owned by the user that runs the server.
4. Start the server.

With the container from [Set up a server](server.md#with-one-container-and-sqlite):

```sh
docker stop wobbo
docker run --rm -v wobbo:/data wobbo sh -c '
  mkdir -p old && mv wobbo.db* old/ && cp backups/extra.db wobbo.db'
docker start wobbo
```

## PostgreSQL

The server doesn't make backups of PostgreSQL. Run this every day, from cron for example:

```sh
docker compose exec -T db pg_dump -U wobbo -Fc wobbo > wobbo-$(date +%F).dump
```

### Put one back

```sh
docker compose stop wobbo
docker compose exec -T db pg_restore -U wobbo -d wobbo --clean --if-exists < wobbo-2027-01-31.dump
docker compose start wobbo
```

## Try it

A backup is only worth something if it works. Put one back on another machine now
and then, and see if you can sign in.

## Only your own data

Everyone can download what they have themselves under *Settings, Your data*, and import that on
another server. This doesn't replace a backup: it has no accounts,
pictures or activity.
