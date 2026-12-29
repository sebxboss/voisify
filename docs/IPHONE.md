# VOISIFY on the iPhone: a remote control for your PC

The iPhone lies next to your keyboard, the music plays on the PC. The app shows what plays, what comes next, your playlists, Liked Songs
and the search, and starts any of it on the PC, in the same order as you see it there. It is a native app without a web page inside.

**It does not play music on the iPhone itself.** Spotify's player for other programs, Soloist, exists for Linux, macOS and Windows only, and iOS
lets no app start a second program. What is left on an iPhone is controlling the Spotify app or playing inside a web page.

You need an iPhone with iOS 17 or newer and VOISIFY 2.5.0 or newer on the PC, set up and connected to Spotify.

## Install

Apple allows apps from outside the App Store only when they are signed with the Apple ID of the person who uses them. VOISIFY is not in the App Store, so you sign it yourself. With a free
Apple ID [Apple sets these limits](https://developer.apple.com/support/compare-memberships/): **the app runs for 7 days, then it has to be signed again**, and at most 3 such apps fit on one iPhone.
With a paid developer membership it lasts longer.

Tapping the `.ipa` on the iPhone does nothing; it goes onto the phone from a PC, with [AltServer](https://altstore.io):

1. On the PC, get `VOISIFY-iPhone-<version>.ipa` from the [latest release](https://github.com/sebxboss/voisify/releases/latest).
2. Install [iTunes from the Microsoft Store](https://apps.microsoft.com/detail/9pb2mz1zmb1s), open it and sign in with your Apple ID.
3. Download [AltServer](https://cdn.altstore.io/file/altstore/altinstaller.zip), unpack it and run `Setup.exe`. Then find AltServer in the Start menu and choose *Run as administrator*. It sits next to the clock.
4. Connect the iPhone with a cable, unlock it and tap *Trust*.
5. **Hold Shift** and click AltServer's icon next to the clock. Choose *Sideload .ipa*, your iPhone, and the file. Without Shift the entry says *Install AltStore* instead.
   It asks for your Apple ID, because Apple signs the app for you; AltStore says it sends it to Apple only. An extra Apple ID made just for this keeps your real one out of it.
6. On the iPhone: *Settings, General, Profiles & Device Management*, tap your Apple ID, then *Trust*.
7. On the iPhone: *Settings, Privacy & Security, Developer Mode*, switch it on and restart.

After 7 days do step 5 again, without deleting the app first. To have it renewed by itself, choose *Install AltStore* in step 5 and add the `.ipa` in AltStore on the iPhone: *My Apps*, **+**.
AltStore then tries to renew it in the background while AltServer runs on the PC and both are in the same Wi-Fi. More in [AltStore's guide for Windows](https://faq.altstore.io/altstore-classic/how-to-install-altstore-windows).

## Connect

1. On the PC: *Settings, iPhone remote*, switch it on. If Windows asks about the network, allow **private networks**.
2. With the app installed, open the iPhone's Camera, point it at the code and tap *Open in VOISIFY*.
3. Allow the local network when the iPhone asks.

From then on it connects by itself whenever you open it, also while VOISIFY is in the tray.

## Use

- **Tap the cover** to play or pause, **swipe it** left or right for the next or previous song. No need to look.
- Hold a song for *Play next*.
- Lying on its side, the cover moves to the left and the buttons to the right.
- Lists are sorted as on your PC. Sorting and changing playlists, lyrics, the equalizer and Gaming Mode stay on the PC.

It works while it is open. iOS ends connections of apps in the background, so there are no buttons on the lock screen.

## When it does not connect

- **The camera says "No usable data found"** or shows nothing to tap: the VOISIFY app is not on this iPhone yet. Only the app can read the code, so do [Install](#install) first.
- **"Looking for VOISIFY on your PC…"**: VOISIFY has to run on the PC, and both have to be in the same Wi-Fi without a VPN. Guest networks often keep devices apart.
- On the iPhone, *Settings, Privacy & Security, Local Network*: VOISIFY has to be on.
- On the PC, *Windows Security, Firewall, Allow an app through firewall*: VOISIFY needs a tick for the kind of network you use. Windows treats many home Wi-Fis as *Public*;
  *Settings, Network & internet, Wi-Fi, properties* changes yours to *Private*.
- **"Your PC has a new code"**: the switch on the PC was turned off and on. Scan the code again.
- The app does not open any more: the 7 days are over. Sign it again.

## How it works, and what is safe about it

VOISIFY listens on TCP port 43129, only while the switch is on. The code on the screen holds a random secret of 256 bits and the PC's addresses. The secret never goes
over the network: both sides mix it with a random number from each of them into two keys for one connection and seal every message with them (ChaCha20-Poly1305, with counted messages).
Without the code nobody in your Wi-Fi can press a button or see what you play, and replaying a recorded message does nothing. The iPhone gets no access to your Spotify account or keys; it can only ask VOISIFY
for what is described above. It loads covers straight from Spotify's picture servers. Whoever photographs the code can use it: switch the remote off and on for a new one.

## Building and testing it

`python3 ios/build.py <folder>` on a Mac with Xcode 26 makes the `.ipa`; there is no project file and nothing to install. `ios/Check/simulator.sh <folder>` starts the app in the simulator with a made-up
PC and takes pictures. The *iPhone* workflow does both on GitHub's Macs.

The connection (`ios/Core`) also runs on Linux, where it is tested against the real PC program: `swift build --package-path ios --scratch-path <folder>`, then
`SWIFT=<folder>/debug/check node tests/remote.mjs`.
