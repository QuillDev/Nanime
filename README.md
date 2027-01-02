# Nanime

Nanime is a self-hosted anime library and streaming PWA. It scans local media,
tracks playback, serves subtitles and audio tracks, and uses ffmpeg for HLS
playback and transcoding. Match shows and seasons with AniList or [TVmaze](https://www.tvmaze.com/) in **Match metadata**.
TVmaze data is adapted under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
A TVmaze show match covers all seasons and does not sync to AniList.
AniList account sync and qBittorrent download management are optional.
Admins can install [Mangayomi](https://github.com/kodjodevf/mangayomi) JavaScript
anime sources from a repository link, search them, and download whole seasons into
the library.

![Nanime library home](docs/library.jpg)

![Nanime show page](docs/show.jpg)

## Setup

See the [setup guide](setup.md) to install, configure, and run Nanime.

For updates on the hosted machine, follow the [deployment runbook](DEPLOYMENT.md).

## Playback

Devices that decode the episode's video (H.264 everywhere, HEVC and AV1 where the
browser can) get it untouched. Everything else is converted to H.264 as it's
watched, starting wherever the viewer starts, and every converted 2-second piece
is kept in `.nanime-segments/` in the library. Later plays and seeks reuse what's
already converted, so an episode is converted at most once, a piece at a time.
A device whose decoder fails on video it claimed to support (some Android TVs
with 10-bit HEVC) switches to the converted stream by itself and remembers that
for 30 days.

## Watch together

Choose the people icon labeled **Party** in the navigation bar to **Create party**,
paste an invite to **Join party**, or copy your current party's invite link. You can
create and join before choosing an episode. The icon opens a small panel beside
the navigation bar, with a live member list and host-only **Remove** controls.
Click outside or press Escape to dismiss it. Removing a member disconnects that
tab from the party, including after a refresh. The player's three-dot menu also offers
**Start watch together**. Share invites with another signed-in user of the same
server. The host controls play, pause, seeking, and playback speed; guests
keep their own audio, subtitles, volume, and watch history. Guests may need to
press **Enable playback** once if their browser blocks autoplay.

The same invite link follows the host across episodes and shows. Closing the
player keeps the session open while the host browses; guests wait for the next
selection. Refreshing either browser restores that tab's party membership for the
signed-in account. **Leave session** hands hosting to the longest-connected guest;
**End session** closes the party for everyone. Unexpected host disconnects allow
30 seconds for reconnection before promoting a connected guest. Handoffs pause
playback so the new host can resume when ready. Old tabs cannot reclaim control
after a handoff. Empty, abandoned parties expire after 24 hours.

Watch together requires a network connection; offline downloads remain independent.

## Watch offline

Choose **Download** or **Download season** from an episode or season menu to save it
on that device, in the browser or the Android app. When the server can't be reached,
Nanime opens with only the saved shows, and progress is sent once it is back. Remove
saved episodes from the same menus or under **Downloads** in your profile. In a
browser this needs HTTPS.

## Library files

Admins can organize the library from **Admin → Files**: browse the folder tree,
create folders, rename, move, and delete files or folders. Moving or renaming a
video takes its subtitle sidecars along, and watch progress, playback history,
show and season mappings, scans, and transcode records follow the media. Every
change is checked on the server against the canonical library root: paths can't
escape it, symbolic links aren't followed, and existing destinations are never
replaced. Changes are journaled for recovery after interruption. Recovery that
cannot prove ownership stops and keeps the affected paths locked instead of
claiming that a rollback succeeded.

Run only one Nanime writer process per library. Journaled filesystem mutations
require Linux/glibc, `/proc`, and a filesystem supporting `renameat2`; unsupported
platforms, volumes, and case-only renames on case-insensitive volumes fail closed.

Private journal staging is kept in the library parent's owner-only
`.nanime-journal/<library-root-hash>` directory, **outside** the downloader's shared
media-root mount. The parent must be writable by Nanime and staging must be on
the same filesystem as the media; cross-device mutations fail rather than copying.
Do not expose that private sibling to downloader containers or other untrusted
writers. Root/directory topology and private staging remain trusted application
storage, not a defense against an uncoordinated process with full host-user access.


**Delete** moves items to `.nanime-trash/` inside the library, and **Undo** restores
them; there is no permanent purge in the app, so empty that folder manually when
you're sure. Files owned by qBittorrent torrents (downloading or seeding) are
locked, along with the folders containing them, so seeding never breaks. If
qBittorrent is configured but unreachable, renames, moves, and deletes pause until
it responds. Active transcodes, offline-copy preparation, and uploads lock their
files as well.

## Android app

The web and Android apps share the Blood UI in `blood/client/`. `android/` runs
it over Media3 ExoPlayer on phones and Android TV. Enter your server address on
the sign-in screen once; the app remembers it and your session across restarts.

After the [web setup](setup.md), local Android builds need Linux x86-64, JDK 21,
Android SDK 37 and NDK 29. `android/build.sh` builds an arm64 debug APK. Add
`--sample` for the synthetic clip or `--armv7` for 32-bit ARM. `--release` builds
one APK for both architectures (Android 11+). Stock Blood 0.0.27 lacks the TV
target, so the build applies `patches/blood-0.0.27-armv7.patch` to its own copy
of that release, kept in `~/.cache/nanime-blood-armv7` until the patch, Blood or
Clang changes. It leaves the installed compiler unchanged.

There are no automatic checks on PRs. Publishing a GitHub
release tagged `android-v<version>` builds and attaches the signed `nanime.apk`.
Once the server [publishes it](DEPLOYMENT.md), installed apps can update after
the user allows Nanime to install updates once.

The same APK runs on Android TV, where it shows up in the launcher row and is
driven by the remote: arrows move between items, OK opens them, and Back closes
menus, dialogs and the player before going back a page. In the player, Left and
Right skip 10 seconds, OK plays or pauses, and Up or Down brings up the controls.

To sign a TV in, scan the QR code on its sign-in screen with a phone that is
signed in to Nanime (or open `/link` on the phone and type the code), then
confirm. A phone browser that isn't signed in offers to open the Android app,
which is. The TV gets its own session for the user who confirmed.

## Metadata outages

If metadata providers are unavailable, open **Match metadata → Link manually
(no API)** and enter a title and AniList anime ID. This saves a local mapping
without validating the ID or fetching artwork. Refresh metadata after the API
recovers to fill in missing details. AniList progress synchronization still
requires its public API.

## Agents (MCP)

`nanime-server mcp` is a stdio MCP server that lets an agent search the installed
source plugins, list a result's episodes and queue them through Nanime's
downloads, then watch, pause, resume or cancel them. Create a key under
Admin → Agents: the dialog shows it once, inside a setup prompt to paste into
Hermes, Codex or Claude Code (`NANIME_URL`, `NANIME_KEY`). A key acts as the admin who
made it through the same routes as the web app, can't manage keys or users,
and stops working when revoked. Adding repositories and installing sources
stays in the web app.

## Verify

```sh
bun run build
bun run check
bun test tests
(cd blood && blood check --all-errors && blood test nanime && blood test server)
```

See [`SECURITY.md`](SECURITY.md) to report a vulnerability.
