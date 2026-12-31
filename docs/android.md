# Android app

The app works with Android 8 and newer, and does nearly everything that the website does. It keeps
your tasks on the device, so it also works [without a connection](offline.md).

It's a beta. [Build it yourself](#build-it) until there is a release with it.

## Sign in

Enter the address of your server. Your browser then opens to sign in there, so every way to sign in
works, such as single sign-on and two-step sign-in. The app never sees the password you type there. The server has
to be as new as the app.

Without HTTPS, the app warns you first, as anyone on the way can then read along.

From Android 17, Android asks whether Wobbo may reach devices on your local network. A server at home
needs that. You can change it later in the settings of Android, under the permissions of Wobbo,
**Nearby devices**.

Tap your name under **Browse** to add another account, also on another server. To use another account
on the same server, sign out in the browser first.

## Reminders

Turn them on under **Settings, Reminders**. Reminders for tasks with a time come from the device
itself, also when it's offline. For comments and assigned tasks there are two ways:

- Right away, with an app that passes on notifications through [UnifiedPush](https://unifiedpush.org), such as ntfy.
- About every 15 minutes without one, when Android allows it.

## What opens the website

The administration, API keys, webhooks, imports, wall displays and connecting single sign-on.

## Build it

You need JDK 21 and the Android SDK. The app is in `android/`:

```sh
cd android
./gradlew assembleDebug        # app/build/outputs/apk/debug, to work on it
./gradlew assembleBeta         # as fast as a release, signed with the debug key of this computer
./gradlew testDebugUnitTest
```

These install next to each other and next to a release, but only one of them can receive you back
from the browser without asking which.

For a release on this computer, set `ANDROID_KEYSTORE` to the path of a keystore, `ANDROID_KEYSTORE_PASSWORD`, and
`ANDROID_KEY_ALIAS` when it isn't `wobbo`. Then run `./gradlew assembleRelease`.

## Sign releases

GitHub adds a signed APK to every [release](development.md#publish-a-version), once it has a key.
Android only installs an update that is signed with the same key, so keep the file and its password
safe. Without them, everyone has to install the app again.

1. Make the key, and choose a password when it asks:

   ```sh
   keytool -genkeypair -keystore wobbo.keystore -alias wobbo -keyalg RSA -keysize 4096 -validity 20000
   ```
2. Add two secrets on GitHub, under **Settings, Secrets and variables, Actions**:
   `ANDROID_KEYSTORE` with the output of `base64 -w0 wobbo.keystore`, and `ANDROID_KEYSTORE_PASSWORD`.

Without these secrets, releases are published without the app.

## Versions

The version is that of the server in `Cargo.toml`. What typing a date means is tested with the same
cases as the website, in `tests/`.
