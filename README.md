# VOISIFY

A music player for Windows 10 and 11 that stays out of your game's way. It plays Spotify's music on your account. It is one
native program written in Rust: no browser engine, no Spotify app, no browser tab.

**[Download the latest version](https://github.com/sebxboss/voisify/releases/latest)**

There is a native app for Android too, built on the same idea: **[docs/ANDROID.md](docs/ANDROID.md)**. The rest of this page is about the PC.
An iPhone can be the remote control for VOISIFY on the PC: **[docs/IPHONE.md](docs/IPHONE.md)**.

## Install

Run `VOISIFY_2.6.1_x64-setup.exe`. It installs for your user only, so it asks for no administrator rights, and replaces
an older VOISIFY if one is there. It asks whether you want a shortcut on the desktop and whether VOISIFY should start together with
Windows; without a window: `/S /DESKTOP=1 /AUTOSTART=1`. Windows shows "Windows protected your PC" because the file is not code-signed:
choose **More info**, then **Run anyway**.

## Connect your account

You need Spotify Premium and two keys that you make once in Spotify's dashboard: a Client ID for your playlists and a Soloist key
for the sound. Then you pick VOISIFY once in the device list of Spotify on your phone. Coming from 1.x, only the second key and the phone are left to do.
**[docs/LOGIN.md](docs/LOGIN.md) explains it step by step**, what to do when it fails, and how login works inside.

The sign-in is stored in Windows Credential Manager. Settings and pins stay on the PC. Apart from Spotify, two free
services are asked, without any key or name of yours. [lrclib.net](https://lrclib.net) gets title, artist, album and length of a song while you have
the lyrics open; *Settings, Sound, Lyrics* turns that off. And while Spotify refuses to search, lrclib.net and
[ListenBrainz](https://listenbrainz.org) get the words you search for.

## What runs on your PC

| Process | What it does |
|---|---|
| `voisify.exe` | the window, the tray icon, everything you see. It draws its own picture with the processor and does not touch the graphics card |
| `soloist.exe` | Spotify's own small player without a window, which plays the sound. VOISIFY fetches it from Spotify, starts it, ends it and keeps it up to date |

- The background is the song's cover, blurred and tinted once per song into a still picture.
- Only the parts of the window that change are redrawn. While music plays that is two small updates a second (four with the lyrics open), in Gaming Mode one every two seconds.
- A cover is shrunk to the size it is shown in while it is unpacked, two at a time, so a page full of covers needs little more memory than an empty one.
- In the tray nothing is drawn and the pictures are thrown away. Music goes on. While nothing plays, the player gives its memory back too.
- Gaming Mode stops all animation, lets go of pictures and runs VOISIFY in Windows' efficiency mode, except while you use its window. It turns on by itself when a game or video fills the screen, also in a borderless window, and says so. The sound always keeps its own, higher priority.
- The equalizer runs only while it is on. It takes a copy of what `soloist.exe` plays (Windows 10 version 2004 or newer), turns the original down to nothing and plays the changed copy. When that is not possible, the music goes on as it was.

## What is in it

- **Home** shows the song as big as the window allows, what comes next beside it, and your rows below.
- **Your library on the left**: Liked Songs, pinned lists, what you played last, then all playlists, artists and albums. The button on top folds it
  out to show names; there, a click on a cover plays, a click on the name opens. With covers only, a click opens and a double click plays.
  *Settings, Layout* turns it off. Spotify does not tell other apps about playlist folders, so lists inside folders appear one by one.
- **Your playlists, your way**: drag a song to another place, *Add songs* on the playlist's page, or right click any song and *Add to a
  playlist*. All of it is changed on Spotify too. It works for playlists of your own and for shared ones; Spotify asks for your permission once.
- **Always up to date**: what you add, move or remove in the Spotify app shows up by itself, at the latest a minute later, while the playlist is open.
- **Sorting** by title, artist, album, date added or length, remembered per playlist and for Liked Songs. The music follows the order you see;
  on Spotify the playlist stays as it is.
- **Songs in order**: Play, or a click on a song, always goes on in the order you see, even if shuffle was on before. The *Shuffle* button of a list shuffles that list
  only, and the shuffle button in the player changes what plays right now.
- **Mixes for You**: *Heavy rotation*, *Old loves*, *Liked, shuffled* and *Surprise me* are put together by VOISIFY itself, fresh with every click.
- **Lyrics** (`T`): lit line by line, word by word where the collection knows the words' times. A click on a line jumps there.
- **Equalizer** (`E`): ten bands, 16 ready-made curves, and volume up to 400 % with a limiter against distortion.
- **Devices** (`D`): move the music to a phone, TV or speaker of yours, and back to this PC.
- **Recommended for You**: songs by artists who make music with the ones you play; without any history, what is new in the big genres.
- **Up next** (`Q`): the whole queue. Click a song to jump to it.
- **Right click** on any song, album, playlist or artist: play, play next, shuffle, like, add to a playlist, pin, go to the album or artist, copy the link.
- **Mini window** (`Ctrl M`): a small player that stays on top of other windows. Games in exclusive fullscreen cover it; borderless ones do not.
- **Big screen** (`F11` or a click on the cover): only the music, for a second monitor.
- **iPhone remote**: a small native iPhone app that controls the music on this PC over your own Wi-Fi. Off until you switch it on in *Settings, iPhone remote*.
- **On Discord**: your profile shows the song, its cover and time bar, "VOISIFY, made by SebX", a **Listen on VOISIFY** button that plays the song in VOISIFY on the PC of whoever clicks it, and a **Download VOISIFY** button. Title, artist and cover lead to their pages on the web, and the member list says "Listening to" the song. Off until you switch it on, see below.
- **Settings**: eight themes or any color, or the color of the song; background, blur, tint; sizes and corners; rows of Home; movement;
  equal loudness, exclusive sound, sleep timer; Gaming Mode, tray, start with Windows.

## Show what you listen to on Discord

1. Open [Discord's developer page](https://discord.com/developers/applications), choose **New Application** and call it `VOISIFY`. That name is what your profile says.
2. Optional: give it [the VOISIFY logo](brand/discord.png) as its icon.
3. Copy the **Application ID** (it is not a secret).
4. In VOISIFY: *Settings, Games and Windows, Show on Discord*, then paste the ID.

**Listen on VOISIFY** is for friends who have VOISIFY 2.6.1 or newer on their PC (and Spotify Premium, like everyone). For everyone else there is **Download VOISIFY**.

Discord's program has to be open on the same PC, and it shows the activity only if *Activity Privacy* in Discord's settings allows it. VOISIFY talks to it
directly on your PC; nothing goes to VOISIFY's makers, and Discord gets the song's title, artists and cover.

## Keys

`Space` play or pause, `Ctrl ←` `Ctrl →` previous and next song, `↑` `↓` volume, `M` mute, `L` like, `Q` Up next, `T` lyrics, `E` equalizer,
`D` devices, `Ctrl K` search from anywhere,
`Ctrl M` mini window, `F11` big screen, `Alt ←` back, `Esc` close. The media keys of your keyboard work too.

## When something goes wrong with the music

VOISIFY checks every start: when no sound comes, it tries a second way by itself and only then says why it did not work. A lost connection to
the player is made anew while the music plays on, and a player that crashed is started again where the song was.
If it still misbehaves, *Settings, Account, Copy report* says what the player did last. It holds song titles, but no keys or passwords.

## Limits set by Spotify, not by VOISIFY

- Playing needs Premium.
- *Made For You* only shows Spotify mixes you have saved to your library. Other apps cannot read the rest.
- Some playlists made by others cannot be listed song by song. They still play.
- Each key may only ask Spotify a limited number of questions; Spotify does not say how many. VOISIFY remembers the answers, on disk too, and does not
  ask while it plays. When the quota is used up all the same, remembered lists stay, *Recently Played*, *Your Favorite Artists* and *Most Played* come from what was
  played here, and rows without an answer are replaced by Spotify's own playlists: the player takes those straight from Spotify, without the key's quota. Search goes on too: it looks through what VOISIFY has seen, asks lrclib.net and ListenBrainz for titles, and
  ListenBrainz for the matching songs on Spotify. It finds songs that way, no new albums or artists, and not every song; the first search can take ten seconds or more, because ListenBrainz is slow to answer. A link copied from Spotify always works in the search box.
  *Settings, Account* shows how many questions there were in the last hour.
- Apps published to other people need Spotify's approval and must follow its design rules, which cover names that resemble
  "Spotify". Check those before you hand VOISIFY to others.

## Known limits of VOISIFY

- Screen readers cannot read the window. The 1.x versions had that from the browser engine.

## Build it yourself

On Windows, with [Rust](https://rustup.rs) and the Visual Studio C++ build tools: `cargo build --release`.
On Linux, with `mingw-w64`: `cargo build --release --target x86_64-pc-windows-gnu`.
The installer: `makensis -DVERSION=2.6.1 -DEXE=<path to voisify.exe> -DOUT=setup.exe installer/voisify.nsi`.

| Where | What |
|---|---|
| `src/main.rs` | window, tray, the loop that draws |
| `src/app.rs` | what VOISIFY knows and does |
| `src/player.rs` | what plays, put together from the player's reports and your clicks; tested with events in every order |
| `src/pages.rs`, `src/panels.rs`, `src/ui.rs` | the pages, what lies over them, and the parts they are made of |
| `src/side.rs` | the library on the left |
| `src/raster.rs` | draws the picture without a graphics card |
| `src/images.rs`, `src/color.rs` | covers, background, colors from the cover |
| `src/spotify.rs`, `src/login.rs` | Spotify's Web API and the sign-in |
| `src/engine.rs` | Soloist: download, key, start, recovery |
| `src/sound.rs`, `src/os_sound.rs` | the equalizer: filters and limiter, and Windows' sound cards |
| `src/lyrics.rs` | lyrics from lrclib.net |
| `src/find.rs` | search without Spotify's search |
| `src/store.rs` | settings, and taking them over from 1.x |
| `src/phone.rs`, `ios/` | the iPhone remote: the PC's side and the app |
| `src/discord.rs` | the song on your Discord profile |
| `brand/logo.py` | draws the logo and every picture made from it |
| `android/` | VOISIFY for Android |
| `tests/` | `cargo test`, and `node tests/native.mjs`, and `node tests/music.mjs`, which run the real program on Linux against a fake Spotify and a fake player with bad habits (needs Xvfb, xdotool, ImageMagick, Playwright). `tests/sound.sh` plays a tone through the equalizer in Wine and measures what comes out |
| `legacy/` | VOISIFY 1.4.0, the version with the browser engine, and `tools/art.py`, which made the old icons and the haze |

Typeface: Geist (SIL Open Font License). Icons: Lucide (ISC). Not affiliated with or endorsed by Spotify.

Made by **SebX** · Discord: <https://discord.gg/qf75pp4BBE>
