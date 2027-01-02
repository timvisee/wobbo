# Set up a server

Wobbo is a single program with the web interface inside. It keeps everything in
PostgreSQL or SQLite. To look around first, [try the demo](https://demo.wobbo.app/).

| | Good for |
| --- | --- |
| **PostgreSQL** | Any size. Use it from about a thousand accounts. |
| **SQLite** | A household or small team. Nothing else to run. |

Both get [daily backups](backups.md). You can [change from one to the other](#change-to-another-database) later.

## With containers and PostgreSQL

Save [`compose.yaml`](../compose.yaml) in a new directory. Then choose a password for the
database, and start both:

```sh
echo "POSTGRES_PASSWORD=$(openssl rand -hex 24)" > .env
docker compose up -d
```

The common settings are in `compose.yaml`. Remove the `#` in front of one to use it, and run
`docker compose up -d` again. All [other settings](configuration.md) work there as well.
`docker compose logs wobbo` shows whether it started, and what is wrong otherwise.

The password is only used when the database is created, so changing it later takes more than changing `.env`.

Everything is in two volumes: `db` has the database, and `data` the [daily backups](backups.md).
`docker compose down` keeps them, but `docker compose down -v` deletes them.

## With one container and SQLite

```sh
docker run -d --name wobbo --restart unless-stopped \
  -p 127.0.0.1:8080:8080 -v wobbo:/data \
  -e WOBBO_PUBLIC_URL=https://todo.example.com docker.io/timvisee/wobbo
```

Leave out `WOBBO_PUBLIC_URL` until you have [HTTPS](#https), as signing in only works
over HTTPS with that address. Podman works the same.

The image is for amd64 and arm64, such as a Raspberry Pi with a 64-bit system. `ghcr.io/timvisee/wobbo` is the
same image, from GitHub. Instead of `latest` you can ask for a version, such as `v0.1.0`, or for the latest of
`v0.1` or `v0`.

To build the image yourself, run `docker build -t wobbo .` in the source code. With `podman build`, add
`--format docker` if you want it to check the health of the server.

## Without containers

Download the program for Linux from the [latest release](https://github.com/timvisee/wobbo/releases/latest),
unpack it, and run `sudo install wobbo /usr/local/bin/`. Or build it yourself, for which you need Rust
and Node.js:

```sh
(cd web && npm ci && npm run build)
cargo build --release
sudo install target/release/wobbo /usr/local/bin/
```

To start it with systemd, give it a user first:

```sh
sudo useradd --system --home-dir /var/lib/wobbo --shell /usr/sbin/nologin wobbo
```

Then save this as `/etc/systemd/system/wobbo.service`:

```ini
[Unit]
Description=Wobbo
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/wobbo
User=wobbo
# Where the database goes, and the settings in a file called .env
WorkingDirectory=/var/lib/wobbo
StateDirectory=wobbo
# Keep other users out of the database and settings.
StateDirectoryMode=0700
UMask=0077
Restart=on-failure
RestartSec=5
# It can only write in the directory above. For backups elsewhere, add
# ReadWritePaths=/that/directory
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
NoNewPrivileges=yes

[Install]
WantedBy=multi-user.target
```

And start it:

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now wobbo
journalctl -u wobbo   # what it says
```

Settings go in `/var/lib/wobbo/.env`. Run commands as the same user and in the same
directory, so that they find the settings and database:

```sh
sudo -u wobbo sh -c 'cd /var/lib/wobbo && wobbo help'
```

## The first account

Open <http://localhost:8080> and **create your account right away, as the first one
becomes administrator**. Others need an invite, which you create under *Administration, People* in the menu under your
name. You can also allow everyone to sign up, under *Administration, Settings*.

The log says so too, with the address to open. After that you get a page to set up the rest: a
name, who can join, how it looks, and whether HTTPS, email and backups are fine. You can skip
it, as all of that is also under *Administration*. It stays available at `/setup`.

To look around first, fill an empty database with examples:

```sh
wobbo demo                              # with SQLite, in this directory
docker compose exec wobbo wobbo demo   # with compose
docker exec wobbo wobbo demo           # with a single container
```

It prints three accounts to sign in with, and does nothing when there are accounts already. Use
another database for the real thing. With compose, `docker compose down -v` deletes everything to start over.

## HTTPS

Put a reverse proxy in front before others use it. Without HTTPS, everyone on the
way can read along, and browsers don't allow [working offline](offline.md) and
notifications. Set `WOBBO_PUBLIC_URL` to the address that people use.

With [Caddy](https://caddyserver.com), which also takes care of the certificate:

```
todo.example.com {
    reverse_proxy 127.0.0.1:8080
}
```

With nginx:

```nginx
server {
    listen 443 ssl http2;
    server_name todo.example.com;
    ssl_certificate     /etc/ssl/todo.pem;
    ssl_certificate_key /etc/ssl/todo.key;
    client_max_body_size 32m;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    }
}
server {
    listen 80;
    server_name todo.example.com;
    return 301 https://$host$request_uri;
}
```

Newer versions of nginx warn that `http2` has a line of its own now. Both work.
### Nginx Proxy Manager

1. Make sure the proxy can reach Wobbo. When both run in containers on the same machine, create
   a network with `docker network create proxy`. Then add it to the `compose.yaml` of Wobbo, and to the one of
   Nginx Proxy Manager in the same way:

   ```yaml
   services:
     wobbo:
       # What is there already, without `ports`.
       networks: [default, proxy]

   networks:
     proxy:
       external: true
   ```

2. Set the address that people will use, and run `docker compose up -d` for both:

   ```yaml
       environment:
         WOBBO_PUBLIC_URL: https://todo.example.com
   ```

3. In Nginx Proxy Manager, go to *Hosts, Proxy Hosts, Add Proxy Host*:

   | Tab | Field | Value |
   | --- | --- | --- |
   | Details | Domain Names | `todo.example.com` |
   | | Scheme | `http`, also when people use HTTPS |
   | | Forward Hostname / IP | `wobbo` |
   | | Forward Port | `8080` |
   | | Cache Assets | Off. Wobbo tells browsers what to keep. |
   | | Block Common Exploits | On |
   | | Websockets Support | Off, it isn't used. On does no harm. |
   | | Access List | Publicly Accessible. A password here gets in the way of API keys and apps. |
   | SSL | SSL Certificate | Request a new certificate |
   | | Force SSL | On |
   | | HTTP/2 Support | On |

Nothing is needed under *Advanced*: live updates, large imports and the addresses of visitors work as they are.

Does the proxy run on another machine? Then let Wobbo listen on the address of its own machine in your
network, such as `WOBBO_LISTEN=192.168.1.10:8080`, or `192.168.1.10:8080:8080` under `ports`. Use that
address and port in the proxy instead of `wobbo` and `8080`. Others in your network can then go around the
proxy. Block that with a firewall, and set `WOBBO_TRUSTED_PROXIES` to the address of the proxy, so that nobody
can pretend to come from elsewhere.

A *502 Bad Gateway* means that the proxy can't reach Wobbo. *Cross-site request refused* when signing in means that
`WOBBO_PUBLIC_URL` isn't the address in your browser.

### Other proxies

Make sure that the proxy doesn't hold back responses of the type `text/event-stream`. Those are the live updates.

When the proxy is a container too, put it in the same network as Wobbo and let it use
`http://wobbo:8080`. The `ports` in `compose.yaml` aren't needed then.

`X-Forwarded-For` limits guessing passwords by address. It's used when the proxy is
on the same machine or a private network. Only the last address in it counts, so with a tunnel or load
balancer in front of the proxy, let the proxy pass on the real one, or list the addresses of all of them in
[`WOBBO_TRUSTED_PROXIES`](configuration.md). For nginx that is
`set_real_ip_from` with the address of the other, and `real_ip_header X-Forwarded-For`.

## Upgrade

1. [Make a backup](backups.md), and note the current version from `wobbo version`. To go back
   you need both.
2. Read [what changed](../CHANGELOG.md), and get the new version:
   - With compose: `docker compose pull && docker compose up -d`.
   - With a single container: `docker pull docker.io/timvisee/wobbo`, `docker stop wobbo`, `docker rm wobbo`,
     and the same `docker run` as before. Everything is in the volume.
   - Without containers: install the new program in the same place, and run `sudo systemctl restart wobbo`.
3. The database is changed when the server starts. An older version can't use
   it after that, so going back means putting back the backup.
   To run an older version, put it in `compose.yaml`, such as `image: docker.io/timvisee/wobbo:v0.1.2`, or at the end of
   `docker run`. Then follow [these steps](backups.md#when-the-database-is-broken).

If your `compose.yaml` has no `data` volume yet, add it as in the [current one](../compose.yaml).
Otherwise the daily backups are gone with every upgrade.

Pages that are open say that there is a new version, and load it by themselves once nobody used them for half
an hour. The [Android app](android.md) doesn't update itself: install the new APK. To keep people out while you work on it, use
[maintenance mode](administration.md#maintenance-mode).

## Change to another database

This copies everything from SQLite to PostgreSQL, or the other way around. The new
database must be empty, and the old one stays as it is.

1. [Upgrade](#upgrade) first. Both databases must be of the same version.
2. Stop the server, as changes that are made after this are not copied.
3. Copy everything:

   ```sh
   wobbo copy-database sqlite://wobbo.db postgres://wobbo:password@localhost/wobbo
   ```

4. Does anyone [keep in sync with another app](features.md#keep-in-sync-with-another-app), and did you not set
   `WOBBO_SECRET_KEY` yet? Then set it to what is in `wobbo.db.key`, next to the SQLite database. Without it,
   they have to enter the key of the other app again.
5. Set `WOBBO_DATABASE_URL` to the new database, and start the server.

It copies everything or nothing, and counts at the end. People stay signed in.

From the single container with SQLite to compose, with a volume called `wobbo`. First put the settings that you
gave with `-e` in `compose.yaml`, and the secret that the third command shows, if there is one, as `WOBBO_SECRET_KEY`:

```sh
docker stop wobbo
docker compose up -d db
docker run --rm -v wobbo:/data docker.io/timvisee/wobbo cat wobbo.db.key
docker compose run --rm -v wobbo:/old wobbo \
  sh -c 'wobbo copy-database sqlite:///old/wobbo.db "$WOBBO_DATABASE_URL"'
docker rm wobbo   # the volume stays
docker compose up -d
```

## Monitoring

`/healthz` answers with status 200 when the server works, also during maintenance, and with 503 when it
can't reach the database. It needs no account, so any monitor can check it.

For Prometheus there is `/metrics`, with the size of the database, memory, and whether and when the last
backup worked. It's off until you set `WOBBO_METRICS_TOKEN` to a secret of at least 16 characters, for example
from `openssl rand -hex 24`:

```yaml
scrape_configs:
  - job_name: wobbo
    scheme: https
    authorization:
      credentials: the-token
    static_configs:
      - targets: [todo.example.com]
```

To hear about a failed backup, or one that is older than two days:

```
wobbo_job_failed{job="backup"} == 1 or time() - wobbo_job_finished_time_seconds{job="backup"} > 2 * 86400
```

## When it doesn't start

The last lines of the log say why. Some things that happen:

- **Can't reach the database yet**: it keeps trying for a minute, as PostgreSQL may still be starting.
- **Can't use the database**: the directory doesn't exist, belongs to another user, or its disk is full.
  In the container everything runs as user 1000, so a directory that you mount must be writable for that.
- **There is no database at …**: that file doesn't exist. Add `?mode=rwc` to the address to create it.
- **Something else uses this port**: change `WOBBO_LISTEN`, or the first number of `-p` with a container.
- **The database was used by a newer version**: an upgrade can't be undone without a backup.
- **A setting does nothing**: it warns about names that it doesn't know, which are often typing mistakes.

## Good to know

- Run a single instance. Live updates don't reach users on another one.
- When the database goes away the server keeps running, and continues once it's back. The log says so.
- Stopping takes a moment, or up to 15 seconds when it is in the middle of something.
- Dates and times have no timezone: 9:00 is 9:00 wherever you are.
