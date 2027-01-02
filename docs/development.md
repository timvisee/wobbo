# Development

You need Rust and Node.js. This runs the server with SQLite on <http://localhost:8080>:

```sh
(cd web && npm install && npm run build)
cargo run
```

For the web interface with hot reloading, leave that running and open <http://localhost:5173> after:

```sh
cd web && npm run dev
```

`cargo build --release` puts everything in one binary, including the web
interface from `web/dist`, so run `npm run build` first.

```sh
cargo test
TEST_DATABASE_URL=postgres://user:password@localhost/db cargo test
(cd web && npm run check && npm test)
```

The browser tests start a server of their own for each test, using what was built
last:

```sh
(cd web && npm run build) && cargo build
cd web && npx playwright install chromium firefox webkit
npm run test:browser -- --project=chromium
```

`wobbo demo` fills an empty database with examples, which is useful to try things with:

```sh
export WOBBO_DATABASE_URL='sqlite://demo.db?mode=rwc'
cargo run -- demo "plenty of examples"   # the password for all accounts
cargo run
```

## Screenshots

This takes all pictures in `docs/images`, and writes [the page](screenshots.md) that shows them.
It starts a server with the examples, so it doesn't touch your data.

```sh
(cd web && npm run build) && cargo build
cd web && npm run screenshots
```

Which pictures there are, and what is written with them, is in `web/screenshots/docs.spec.ts`.
The README shows light or dark pictures, depending on the theme of the reader. Those marked with `both` there are taken in both.

## Features that can be turned off

`web/src/lib/features.ts` lists them, each with whether it's `on` for people who didn't choose.
Only choices are stored, so changing that also changes it for everyone who never touched it.

To add one, put it in that list and check `uses('name')` wherever someone can start using it. Keep
showing it on tasks that have it already, as others may have set it up in a shared project.

## Wobbo, the mascot

The app is named after the face in its icon. As a figure, Wobbo is drawn in
`web/src/ui/Mascot.svelte`, in a few moods. `design/mascot` has them as files, for use elsewhere.

The headers of projects are drawn by `design/headers`. Run `node design/headers/make.mjs` after a change there, which
writes them to `web/src/headers` for both the website and the apps.

Show Wobbo for a greeting, when everything is done, or when something can't be found or reached.
Not next to people's tasks, as those are what the app is about. An `Empty` with a `mood` does this.

## The website

`website/` is what is on [wobbo.app](https://wobbo.app): plain files, to put on any web server that shows `index.html` for
a directory and `404.html` for what doesn't exist. Nothing is loaded from elsewhere. To look at it:

```sh
python3 -m http.server --directory website 8000
```

Pushing a change in `website/` to `master` puts it online with GitHub Pages, see `.github/workflows/website.yml`.
The domain is in the settings of the repository, under *Pages*.

The start page moves: `show.js` pulls the camera back from Wobbo's face, `sky.js` picks the sky and the season, and
`play.js` has the cards and the Wobbo who sleeps. Add `?hour=23` or `?season=autumn` to the address to see another
moment, or click the sun and the house. With less motion in the settings of the device, the page stays calm.

The text field on the start page uses the parser of the app. Build it again after changing `web/src/lib/quickadd.ts`
or `website/demo.ts`, and take new pictures when the app looks different:

```sh
cd web
npm run website            # writes website/assets/demo.js
npm run website:pictures   # needs the server, like the other screenshots
```

Those of the phone, `website/assets/phone-*.webp`, come from the [Android app](android.md) and are taken by hand:
sign in to a server with the examples of `wobbo demo` on an emulator of 1080 by 2400 pixels, take a picture with
`adb exec-out screencap -p` in light and dark, and make it 720 pixels wide.

Sizes in the styles are in `rem`, as everything grows along on screens larger than 1440p. Use `px` only in drawings, for thin lines
and for phones. Look at a change on a small phone (320 pixels wide), a phone on its side, a tablet, and a very large screen.

### The features

[wobbo.app/features](https://wobbo.app/features/) lists everything, and what isn't possible yet. **Keep it up to date**: when you add, change
or remove something that people notice, change this page together with [Features](features.md) and the changelog.

Each `<li>` in `website/features/index.html` is a feature, written by hand:

- Put other words that people may search for in `data-words`, such as those of other apps.
- Say in a `<small>` where it works, when that isn't on the web, Android and iPhone.
- Move what you build out of *Not yet*.

### The tour

[wobbo.app/tour](https://wobbo.app/tour/) shows Wobbo on a computer, on Android and on an iPhone, in light and dark.
Keep it up to date: when a feature is new or looks different, change its stop and take its pictures again.

`web/screenshots/tour.mjs` has all rooms and stops, with the texts and how to get there in each app. The page and the
pictures are both made from it:

```sh
cd web
npm run tour:computer                 # starts its own server with examples, -- -g board for one stop
npm run tour:android                  # or some of them: npm run tour:android board list
npm run tour:iphone
npm run tour:page                     # writes website/tour/index.html
```

For the phones, start a server with the examples of `wobbo demo` first, and set `TOUR_SERVER` to its address if it
isn't `http://127.0.0.1:4010`. On Android, sign in to it in the beta app on an emulator. The iPhone uses `x86sim`, with
the app installed. A picture that looks the same as before isn't written again, which keeps the repository small.

The house and the rooms are drawn in `web/screenshots/tour-drawings.mjs`. A room with `everywhere` has the same pictures
for every device, for what is only on the web. The pictures of syncing use an imitation of Todoist.

`tour.css` and `tour.js` next to the page are written by hand. Add `?on=android` or `?on=iphone` to the address to
begin with that device.

## Publish a version

1. Change `version` in `Cargo.toml` and run `cargo check` to update `Cargo.lock`.
2. Describe the version in [`CHANGELOG.md`](../CHANGELOG.md), under a heading such as `## 1.2.3 (2027-01-31)`.
   That text goes with the release.
3. Commit it, and push a tag with the same version: `git tag -s v1.2.3 -m v1.2.3 && git push origin v1.2.3`.

GitHub then runs all tests, and publishes:

- An image for amd64 and arm64, as `timvisee/wobbo` on Docker Hub and `ghcr.io/timvisee/wobbo`. The page on Docker
  Hub gets the text of `README.md`.
- A release with the program for Linux and the [Android app](android.md#sign-releases).
- The [iOS app](ios.md#send-it-to-testflight), on TestFlight. Choose that build in App Store Connect to
  [send it to the App Store](ios.md#the-page-in-the-app-store).

Versions like `1.2.3-rc.1` don't become `latest`. When something fails halfway, **Re-run failed jobs** continues there.

This has to be set up once:

- Create an access token on Docker Hub that can read, write and delete, as changing the page needs that, and add the secrets `DOCKERHUB_USERNAME` and
  `DOCKERHUB_TOKEN` on GitHub, under **Settings, Secrets and variables, Actions**.
- Add the [key for the Android app](android.md#sign-releases), and [those for the iOS app](ios.md#send-it-to-testflight).
- After the first release, make the image public on GitHub, in the settings of the package.

See [How it works](how-it-works.md) for where to find things.
