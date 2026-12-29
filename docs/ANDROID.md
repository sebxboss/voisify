# VOISIFY for Android

The same idea as on the PC, on your phone: one native app, no web page inside, no Spotify app needed to listen. It is written in
plain Java against Android itself, without any added library, and downloads as about 1.6 MB.

It needs Android 8 or newer on a 64-bit ARM processor (nearly every phone since 2017) and Spotify Premium. The equalizer needs Android 9.

## Put it on the phone

1. Copy `VOISIFY-Android-<version>.apk` to the phone, or download it there, and tap it.
2. Android asks whether your browser or file manager may install apps. Allow it, go back, tap **Install**.
3. Play Protect may say that the app was built for an older version of Android, or that it does not know it. The first is true
   ([why](#why-an-older-android-target)). Choose **More details**, then **Install anyway**.

An update installs over the old version and keeps your sign-in.

Google is introducing a rule that apps from outside the Play Store must come from a registered developer: since September 2026 in Brazil, Indonesia, Singapore and
Thailand, elsewhere from 2027. VOISIFY is not registered. Where the rule applies, Android's own "advanced flow" for apps from unverified developers has to be
switched on first, which takes a restart and a day of waiting, once ([Google's page](https://developer.android.com/developer-verification/guides/faq)).

## Connect it

You need the same two keys as on the PC, and you can use the very same ones: [docs/LOGIN.md](LOGIN.md) shows how they are made.

1. **Your music.** Paste the Client ID, tap *Connect Spotify*, press **Agree** in the browser. The page then has a button back to VOISIFY.
2. **The sound.** Paste the Soloist key and tap *Save key*. VOISIFY fetches the player from Spotify, about 14 MB.
3. **Pairing, once.** Open Spotify, on this phone or on another one in the same Wi-Fi, play any song, tap the devices icon, choose **VOISIFY Phone**.

From then on Spotify's own app can stay closed, or be removed.

## If something does not work

| What you see | What helps |
|---|---|
| **VOISIFY Phone** is not in Spotify's device list | Both must be in the same Wi-Fi, without a VPN and without a guest network. Leave VOISIFY's page *Set up the player* open meanwhile. |
| Music stops after a while with the screen off | The phone maker's battery saver ends apps. Android settings → Apps → VOISIFY → Battery → **Unrestricted**. |
| Anything else about the sound | VOISIFY → Settings → **Copy report**. It holds what the player said last, song titles included, but no passwords or keys. |

## What it does

Home with your lists, mixes and what you play most; search; library; Liked Songs. Playlists can be sorted, rearranged by dragging the handle on the
right, added to and cleaned up, all of it on Spotify too. Changes you make in Spotify show up by themselves. The large player has lyrics, the queue and a
ten-band equalizer. Music goes on with the screen off; the lock screen, headphones and watches control it. It gets quieter for
navigation, pauses for calls and when headphones are pulled out.

Not in this version: choosing another device to play on, Gaming Mode, themes, big screen and the mini window of the PC app.

## What runs on the phone

| Process | What it does |
|---|---|
| `app.voisify` | everything you see, and the sound output |
| `libgnu_ld.so … soloist` | Spotify's own small player without a window. VOISIFY starts it and ends it |

Five minutes after the music has stopped and you have left the app, both the player and the service that keeps it alive are gone.

## How it can work at all

Spotify offers Soloist for Linux, on ARM processors too, **but does not list Android as a supported system**. An Android phone runs a Linux kernel, so the program can run
there, given what it expects around it. That is what [`android/`](../android) adds:

- The GNU C library, which Android lacks, comes with the app. Android ends programs that make certain system calls; `native/libs.py` takes the first few out of the library's start, and `native/pulse.c` answers the rest.
- Soloist speaks to PulseAudio, a Linux sound server. `native/pulse.c` pretends to be its client library and hands the sound to VOISIFY, which plays it the way every Android app does.
- Certificates and name servers, which Linux programs read from files, are written into the app's own folder.

If Spotify changes Soloist, this can stop working until VOISIFY is adapted.

### Why an older Android target

VOISIFY may not contain Soloist: Spotify wants everybody to get it from Spotify. Since Android 10, an app that declares itself made for Android 10 or newer
may no longer run a program it has downloaded. So VOISIFY declares Android 9. For the same reason it cannot be in the Play Store.

## Build it

`python3 android/build.py <work folder>` on Ubuntu; the first lines of the file name the packages it needs. There is no Android Studio and no Gradle.
Tests: `python3 android/build.py <work folder> --check` needs no phone. For the rest: `python3 android/build.py <work folder> --test`, install that on a phone
or emulator, then `node tests/phone.mjs music` (and `edit`, `shade`, `signin`, `trouble`).

The first build makes a signing key in the work folder (`voisify-signing.p12` and its password in `voisify-signing.txt`). **Keep both, and keep them out of git.** Android installs
an update only when it is signed with the same key.
