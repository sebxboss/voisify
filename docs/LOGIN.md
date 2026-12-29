# How login works in VOISIFY

- [Set it up](#set-it-up): what you do, once
- [When something goes wrong](#when-something-goes-wrong)
- [What happens when you press Connect](#what-happens-when-you-press-connect): the technical side
- [What VOISIFY may do with your account](#what-voisify-may-do-with-your-account)
- [If VOISIFY is opened to other people](#if-voisify-is-opened-to-other-people): how login would work then

## The short version

Two things are set up once, on two pages inside VOISIFY:

1. **Your music** (playlists, search, likes). Spotify lets an app in only with a **Client ID**, a key made in its developer
   dashboard. You make one, paste it into VOISIFY and approve it on Spotify's own page in your browser.
2. **The sound.** VOISIFY plays through **Soloist**, a small player without a window that Spotify makes for exactly this. It has
   a key of its own, and it meets your account once through the Spotify app on your phone.

After that VOISIFY plays by itself. The Spotify app and the browser can stay closed. Only the first sign-in has to be repeated, every 6 months.

**Coming from VOISIFY 1.x?** Your Client ID, sign-in and pins are taken over. Go straight to [step 4](#4-set-up-the-player).

You need **Spotify Premium**, on the account that makes the key and on the account that listens. Mobile-only Premium plans do
not count. VOISIFY never sees your password.

## Set it up

### 1. Log in to Spotify in the browser

1. Open <https://accounts.spotify.com/login> and log in with the account you listen with.
2. Then open <https://developer.spotify.com/dashboard> **in the same browser**.
3. The first time, Spotify may ask you to accept its developer terms or confirm your email address. Do both.

**"Your session has expired, please login again", or a white page?** The message is on Spotify's website, not in VOISIFY.
Try these in order and stop when the dashboard opens:

1. Use another browser, such as Edge, and repeat the steps above. Browsers with built-in blocking, such as Brave, can break the page.
2. To stay in Brave: on the dashboard page click the lion icon in the address bar, turn Shields **off** for this site and reload.
3. Remove the old login: click the icon left of the address, open the site's cookies or site data, delete them for
   `developer.spotify.com` and `accounts.spotify.com`, close every Spotify tab and start again at step 1.
4. Turn off VPN and ad blockers, and check that Windows sets the time automatically (Settings, Time & language).
   A wrong clock makes every login look expired.
5. Try a private window. If the dashboard works there, step 3 is the fix for the normal window.

### 2. Make the key

1. In the dashboard choose **Create app**.
2. **App name** and **App description**: anything without "Spotify" in it, for example `My music`. You will see the name when you approve the login.
3. **Redirect URI**: paste this exactly, then press Add if there is such a button:

       http://127.0.0.1:43127/callback

   It must be `127.0.0.1`, not `localhost`, with `http` and without a slash at the end.
4. If the form asks which APIs you use, tick **Web API**.
5. Accept the terms and press **Save**.

### 3. Connect VOISIFY

1. On your app's page in the dashboard, copy the **Client ID** (32 letters and digits).
2. Go back to VOISIFY: it has taken the Client ID from your clipboard already. Press **Connect Spotify**.
3. Your browser opens Spotify's page. Press **Agree**.
4. The tab says "VOISIFY is connected". Close it and go back to VOISIFY.

Ignore the **Client secret**. VOISIFY does not use it, and you should not give it to anyone.

### 4. Set up the player

VOISIFY opens this page by itself when it is needed. Later: **Settings, Account, Set up again**.

1. Open <https://developer.spotify.com/dashboard/soloist>, generate a key and copy it. Paste it into VOISIFY and press **Save key**.
   This is a different key from the Client ID. Treat it like a password.
2. VOISIFY downloads Soloist from Spotify (about 10 MB). If Windows Firewall asks about `soloist.exe`, allow **private networks**:
   your phone has to find the player.
3. On your phone, connected to the **same Wi-Fi or router** as the PC, open Spotify, play any song, tap the devices icon and choose
   **VOISIFY**. The Spotify app on a computer in the same network works too.
4. VOISIFY says "ready to play". You can close Spotify on the phone; it is not needed again.

### Somebody else has the key

The owner of a key can let up to five other people use it: in the dashboard, open the app, go to **User Management**, and add
each person's name and the exact email address of their Spotify account. Those people paste the same Client ID into their
VOISIFY and sign in with their own account.

## When something goes wrong

| You see | It means | Do this |
|---|---|---|
| Browser: `INVALID_CLIENT: Invalid redirect URI` | The address in your app differs from the one VOISIFY uses | Dashboard, your app, Basic Information, Edit: set the Redirect URI exactly as above, save, connect again |
| Browser: `INVALID_CLIENT: Invalid client` | The Client ID is wrong | Copy it again from the dashboard |
| "This Spotify account is not allowed to use this key" | You signed in with an account that neither owns the key nor is on its list | Sign in with the owner's account, or have the owner add you under User Management |
| VOISIFY does not appear in the phone's device list | Phone and PC do not see each other, or the Soloist key is wrong (Soloist does not say so) | Same Wi-Fi, no guest network, no VPN on either. In Windows, set the network to *Private* and allow `soloist.exe` in the firewall (*Allow an app through Windows Firewall*). Then close and open the device list. Still nothing: **Use another key** and paste the Soloist key again. The Client ID does not work there |
| "Cannot reach Spotify to fetch its player" | The download was blocked | Check internet, VPN and antivirus. VOISIFY tries again by itself |
| "Spotify's player stopped" | Soloist ended with the message shown behind it | VOISIFY starts it again by itself. If it keeps happening: Settings, Account, Copy report, then Set up again |
| "Your Spotify sign-in has ended" | Spotify ends every sign-in after 6 months, or you removed the app's access | Press Connect Spotify again; the Client ID is still filled in |
| "Another program is using 127.0.0.1:43127" | Something on the PC occupies the address Spotify reports back to | Restart the PC and try again |
| "your own lists are back at …" or "Spotify has had enough questions of this kind from your key" | Spotify limits requests per key and does not publish the limit. All apps you make in the dashboard share it | Nothing: VOISIFY asks again by itself at that time. Until then it shows what it remembers and Spotify's own playlists, searches in other ways, and everything on the screen plays. A second key does not help |
| "Spotify sign-in timed out" | The browser page was not approved within 5 minutes | Press Connect Spotify again |

To sign out: **Settings, Account, Disconnect**. To unlink the player: **Set up again** in the same place. To also withdraw the permission at Spotify: <https://www.spotify.com/account/apps/>.

## What happens when you press Connect

VOISIFY uses OAuth 2.0, *Authorization Code with PKCE*, the method Spotify prescribes for apps that cannot keep a secret.

```mermaid
sequenceDiagram
    participant V as VOISIFY
    participant B as Your browser
    participant S as accounts.spotify.com
    V->>V: make a random verifier and a random state
    V->>V: listen on 127.0.0.1:43127
    V->>B: open Spotify's page (Client ID, scopes, hash of the verifier, state)
    B->>S: you log in and press Agree
    S->>B: go to 127.0.0.1:43127/callback with a one-time code and the state
    B->>V: code and state
    V->>V: check the state, stop listening
    V->>S: code and verifier
    S->>V: access token (1 hour) and refresh token (6 months)
    V->>S: who is this? (proves that the key accepts the account)
    V->>V: save the refresh token, open Home
```

- **Verifier.** Only its hash travels through the browser. Somebody who catches the one-time code cannot use it without the verifier.
- **State.** An answer that does not carry the state VOISIFY just made is refused, so another web page cannot sign you in to a foreign account.
- **127.0.0.1** is your own PC. The port is open only while you sign in, for 5 minutes at most, and cannot be reached from the network.
- **The last check matters.** Spotify lets any account approve any key and only refuses later requests. VOISIFY therefore asks
  once before it calls you connected, and deletes the token if the key does not accept you.

### Where things are kept

| What | Where | How long |
|---|---|---|
| Password | Nowhere. You type it on Spotify's page only | |
| Access token | In memory | 1 hour, renewed by itself |
| Refresh token | Windows Credential Manager, `VOISIFY/spotify-refresh-token` | Until you disconnect, or 6 months after signing in |
| Client ID, settings, pins | `%LOCALAPPDATA%\app.voisify.desktop\settings.json` | Until you remove them |
| Soloist key and the link to your account | Stored by Soloist itself, in the `soloist\data` folder next to it. VOISIFY hands the key over once and does not keep it | Until you press Set up again |

| Songs played here, remembered lists | `history.json`, `likes.json` and `cache` in the same folder | Until you disconnect |

VOISIFY has no server. It talks to Spotify, to lrclib.net for the lyrics of a song while you have them open, and to lrclib.net and
ListenBrainz with the words you search for while Spotify's own search refuses. Your account, keys and password never go there.

### Every start after that

VOISIFY reads the refresh token, gets a new access token and starts Soloist, which already knows your account. If Spotify answers
that the sign-in has ended, the token is deleted and the login page says why. If Spotify is merely unreachable, nothing is deleted.

### How the player works

VOISIFY starts `soloist.exe` as its own hidden child process and talks to it over a WebSocket on 127.0.0.1. The two end together,
even if VOISIFY crashes. If only the connection breaks, VOISIFY connects again and the music goes on. Spotify does not allow Soloist to be handed on inside other programs and lets every build expire after 90 days,
so VOISIFY downloads it from Spotify on your PC and renews it by itself after 45 days.

### Where the code is

| File | Part |
|---|---|
| `src/pages.rs` | the login page and the player page (`login_page`, `player_page`) |
| `src/spotify.rs` | PKCE, tokens, renewal, requests, error messages |
| `src/login.rs` | receives the answer from the browser |
| `src/engine.rs` | Soloist: download, key, start, recovery, messages |
| `src/os_windows.rs` | Credential Manager |
| `tests/native.mjs`, `tests/music.mjs` | scenarios `login`, `setup` and `trouble`; everything about sound |

The redirect address stands in two places that must agree: `REDIRECT` in `spotify.rs` and `ADDR` in `login.rs`.

## What VOISIFY may do with your account

| Permission | Used for |
|---|---|
| `user-read-playback-state`, `user-read-currently-playing` | Showing what plays on your phone or console |
| `user-modify-playback-state` | Starting songs and making VOISIFY the playing device |
| `user-read-recently-played`, `user-top-read` | Jump Back In, Recently Played, Most Played, Favorite Artists |
| `user-library-read`, `user-library-modify` | Liked Songs and the heart |
| `user-follow-read` | Artists in Library |
| `playlist-read-private`, `playlist-read-collaborative` | Your playlists |
| `playlist-modify-private`, `playlist-modify-public` | Moving, adding and taking out songs, only when you do it in VOISIFY. Sign-ins from before 2.4 lack this; Spotify asks for it when you change a playlist for the first time |

If a later version needs another permission, everybody has to connect once more: Spotify does not add permissions to an existing sign-in.

## If VOISIFY is opened to other people

Nothing in this section is built. It describes what would have to change.

### Up to six people: possible today

Put one Client ID on everyone's PC and add each person under User Management. All of them share that key's quota.

### Any number of people, each with their own key: possible today

This is how VOISIFY works now. Everybody goes through "Set it up" once. Nothing has to be approved for logging in, but handing the
app out is still bound by Spotify's developer terms: no commercial use, and no name or look that can be confused with Spotify's.

### One button, no key: needs Spotify's approval

The login people know from other apps, "Connect Spotify, Agree, done", needs a key that accepts every account. Spotify calls this
the Business tier. It asks for a registered business, checks that business, and has to approve the integration. The application
form is at <https://developer.spotify.com/business/apply>.

With such a key the change in VOISIFY is small:

1. The Client ID goes into the program. It is not a secret with PKCE, so it may be public.
2. The login page loses its four steps and keeps one button.
3. Everything from "What happens when you press Connect" stays the same. No server and no Client secret are added.

Two things would stand in the way and need an answer from Spotify first:

- Soloist, which does the playing, is part of Spotify's Personal tier. A product for the public needs Spotify's agreement.
- Spotify's design rules restrict names that resemble "Spotify". "VOISIFY" may have to change.

### What VOISIFY will not do

Ask for your Spotify password, copy the login cookie out of your browser, or pretend to be Spotify's own app with Spotify's own key.
All three avoid the dashboard, all three break Spotify's terms, and they can cost you the account.

---

Sources: Spotify's documentation on
[PKCE](https://developer.spotify.com/personal/documentation/web-api/concepts/authorization-code-pkce-flow),
[redirect addresses](https://developer.spotify.com/personal/documentation/web-api/concepts/redirect_uri),
[refresh tokens](https://developer.spotify.com/personal/documentation/web-api/concepts/refresh-tokens),
[User Management](https://developer.spotify.com/personal/documentation/web-api/concepts/user-management),
[access tiers](https://developer.spotify.com/personal/documentation/web-api/concepts/access-tiers) and
[Soloist](https://developer.spotify.com/dashboard/soloist), read in December 2026.
