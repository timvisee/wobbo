# iOS app

The app for iPhones needs iOS 17, and does nearly everything that the Android app does. It works offline, like the [Android app](android.md): changes are kept on the device and sent
once the server can be reached. It's being tested through TestFlight, and isn't in the App Store yet.

Turn on reminders under **Browse, Settings, Reminders**. Those for tasks come from the iPhone itself, also offline. Comments
and assigned tasks are only looked for when iOS lets the app run in the background, which can take hours.

The looks of the app and of projects are the same as on the website, and can be changed in the app too.

Hold the home screen to add a widget: for today, for a list of your choice, or to add a task. The first and last also fit
on the lock screen. Tasks can be checked off in the first two. Use **Share** in another app to make a task of a page or text.

No server yet? Tap **Try the demo**. It opens an account with examples on [demo.wobbo.app](https://demo.wobbo.app/), which is deleted after
a day.

You can sign in to several accounts, also on different servers, under **Browse, Settings**.

## Where things are

- `ios/Core` is everything apart from the looks: dates, repeating tasks, quick add, what each page shows, signing in
  and syncing with the server. It uses nothing of Apple, so it's tested on Linux too. Repeating tasks and quick add
  are tested with the same cases as the other apps, in `tests/recurrence.json` and `tests/quickadd.json`. `Space`
  keeps what the server has and what still has to be sent.
- `ios/App` is the app itself, in SwiftUI. The headers of projects are those of the website, in `web/src/headers`, and so are
  the emoji, in `web/src/emoji`. The fonts are those of the Android app.
- `ios/Widgets` and `ios/Share` are the widgets and what shows up when sharing. They run apart from the app, so they never
  touch its changes. What they can't send to the server is left for the app, see `Aside.swift` in the core.
- `ios/Shared` is what those have in common with the app, such as where the accounts are kept.
- `ios/project.yml` describes the Xcode project, which [XcodeGen](https://github.com/yonaskolb/XcodeGen) makes.

Signing in works like in the [Android app](android.md#sign-in), with the same page on the server.

## Test it on Linux

With Docker, in the root of the repository:

```sh
docker run --rm -v "$PWD:/src" -w /src/ios/Core swift:6.4 swift test --scratch-path /tmp/build
```

To also sign in to a real server, start one with the examples of `wobbo demo` and add `--network host` and
`-e WOBBO_TEST_SERVER=http://127.0.0.1:8080`. This adds and changes a few things there.

## Run it on Linux

[x86Sim](https://github.com/x86sim/x86sim) runs Apple's simulator on Linux. Follow its **Setup** and add the SDK from Xcode 27.
Apple only allows its SDK and simulator on its own computers, so whether to do this is up to you. Make an iPhone once, and
build and open the app:

```sh
x86sim device create --model "iPhone 17 Pro" wobbo
x86sim start wobbo
app=$(x86sim dev build ios --platform ios | tail -n 1)
x86sim --phone wobbo install "$app"
x86sim --phone wobbo launch com.timvisee.wobbo
```

The iPhone shares the network of your computer, so a server there is at `http://127.0.0.1:8080`. Use `x86sim open wobbo` to
see and touch the screen. Remove `ios/Wobbo.xcodeproj` after adding or removing files, so that it's made again.

Building needs two more things of x86Sim, `x86sim dev setup swiftbuild` and `x86sim dev setup xcodegen`. If it fails with
`setting up uid map: Permission denied`, AppArmor blocks the sandbox of the first, such as on Ubuntu. Allow it in
`/etc/apparmor.d/swiftbuild-bwrap`, with your own home folder, and load that with `sudo apparmor_parser -r` and its path:

```
abi <abi/4.0>,
include <tunables/global>

profile swiftbuild-bwrap /home/you/.local/share/omarchy-apple-dev/swiftbuild/*/libexec/sweetpad/bwrap flags=(unconfined) {
  userns,
}
```

That program is in your home folder, so anything that runs as you could replace it and use the exception too.

The hourglass for waiting is our own symbol. x86Sim has its own version of Apple's tool for icons, which shows it as a dark
block at one size, such as on the page of a task.

## Build it on a Mac

Run `ios/generate.sh` and open `ios/Wobbo.xcodeproj`. In a debug build, set `WOBBO_SERVER` and `WOBBO_SESSION` in the
environment to start signed in. The second is the value of the `session` cookie.

## Send it to TestFlight

`.github/workflows/ios.yml` builds the app and opens it in the simulator for every change to it. Every
[release](development.md#publish-a-version) also sends it to TestFlight, and so does pushing to the branch `ios` or starting
the workflow by hand. This has to be set up once:

1. Join the [Apple Developer Program](https://developer.apple.com/programs/enroll/).
2. Under [Identifiers](https://developer.apple.com/account/resources/identifiers/list), register the app group
   `group.com.timvisee.wobbo` and the app IDs `com.timvisee.wobbo`, `com.timvisee.wobbo.widgets` and
   `com.timvisee.wobbo.share`. Turn on **App Groups** for all three, and choose that group. Then add the app in
   [App Store Connect](https://appstoreconnect.apple.com/apps) with the first.
3. Create a team key in App Store Connect, under **Users and Access, Integrations**, with the role **Admin**, which
   making a certificate needs.
4. Add four secrets on GitHub, under **Settings, Secrets and variables, Actions**: `APPLE_API_KEY` with the contents of the
   `.p8` file, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, and `APPLE_TEAM_ID` from your
   [membership](https://developer.apple.com/account#MembershipDetailsCard).
5. Add a fifth secret with a key to sign with. This makes one that is kept nowhere else:
   `openssl genrsa 2048 | gh secret set APPLE_SIGNING_KEY`. The workflow makes a certificate for it, and a new one each year.
   Make another key if it may have leaked, and revoke the old certificate under
   [Certificates](https://developer.apple.com/account/resources/certificates/list).
6. In App Store Connect, add yourself to a group for internal testing under **TestFlight**, and install the TestFlight app on
   your iPhone.

Without these secrets the app is only built.

`ios/sign.py` gets the certificate and the profiles, as Xcode can't do that here: Apple doesn't let it see app groups with a
key. So a new part of the app needs its app ID there too, and that ID needs the app group.

## The page in the App Store

The texts and pictures are kept in App Store Connect. The version there has to be the one in `Cargo.toml` to choose a build for
it. Before a review it also needs the address of the [privacy page](privacy.md), **App Privacy**, the age rating, the price, and
how to reach you. Reviewers also need a server and an account to sign in with.
