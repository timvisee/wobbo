# Android app

The app works with Android 8 and newer, and does nearly everything that the website does. It keeps
your tasks on the device, so it also works [without a connection](offline.md).

It's a beta. Download the APK from the [latest release](https://github.com/timvisee/wobbo/releases/latest) and open
it on your phone, which asks whether you allow that. Later versions install over it. You can also
[build it yourself](#build-it).

## Sign in

Enter the address of your server. Your browser then opens to sign in there, so every way to sign in
works, such as single sign-on and two-step sign-in. The app never sees the password you type there. The server has
to be as new as the app.

No server yet? Tap **Try the demo**. It opens an account with examples on [demo.wobbo.app](https://demo.wobbo.app/), which is deleted after
a day.

Without HTTPS, the app warns you first, as anyone on the way can then read along.

From Android 17, Android asks whether Wobbo may reach devices on your local network. A server at home
needs that. You can change it later in the settings of Android, under the permissions of Wobbo,
**Nearby devices**.

Tap your name under **Browse** to add another account, also on another server. To use another account
on the same server, choose **Use another account** on the page that opens.

## Reminders

Turn them on under **Settings, Reminders**. Reminders for tasks with a time come from the device
itself, also when it's offline. For comments and assigned tasks there are two ways:

- Right away, with an app that passes on notifications through [UnifiedPush](https://unifiedpush.org), such as ntfy.
- About every 15 minutes without one, when Android allows it.

Reply to a comment right from its notification. Without a connection, it's sent later.

Reminders can be up to an hour late if Android doesn't let Wobbo use exact times. The page says so then, with a button
to allow it.

## On your home screen

There are three widgets. Add them under **Settings, General**, or from the widgets of your home screen.

- **Today** shows what is for today, and what is overdue. It's for the account that you used last.
- **List** shows a project, a label or another list that you choose, sorted and grouped like in the app. Add as many as
  you like, also for different accounts. On most home screens you can pick another list later by holding the widget.
- **Add task** is only a button to add one.

Tap a circle to complete a task, tap it again within a few seconds to take that back, and tap a name to open the task.
Widgets have the colors that you chose for the app, or those of the project.

Hold the icon of the app to add a task, search or go to today right away.

## Open links in the app

Android only lets an app open addresses that are built into it, which can't work for your own server.
There are two other ways:

- **From the website.** Once you signed in to the app, that browser offers **Open in the app**. After it
  worked once, you can also choose **Always**. Some browsers ask first, or only open an app after a tap.
  Change it in the settings of the website, under **Android app**: **Show banner**, **Automatically open** or
  **Never**. That's also where to turn it on when
  you signed in to the app with another browser.
- **By sharing.** Share the address of a page to Wobbo from any app. Anything else that you share becomes
  a new task, or several when it's a list. You can also select text anywhere and choose **Add to Wobbo** in the menu.

The app opens a link in the account that it belongs to. For a server that you're not signed in to, it
asks before connecting.

## What opens the website

The administration, API keys, webhooks, imports, keeping in sync with another app, wall displays and
connecting single sign-on.

## Build it

You need JDK 21 and the Android SDK. The app is in `android/`:

```sh
cd android
./gradlew assembleDebug        # app/build/outputs/apk/debug, to work on it
./gradlew assembleBeta         # as fast as a release, signed with the debug key of this computer
./gradlew testDebugUnitTest
```

These install next to each other and next to a release. The second is called *Wobbo Beta* and has a purple icon. With
several of them, your phone asks which one to go back to after signing in with the browser.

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

The version is that of the server in `Cargo.toml`. What typing a date means and how Markdown
looks are tested with the same cases as the website, in `tests/`.
