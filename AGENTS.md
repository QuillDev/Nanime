# Nanime agent guide

Nanime is a self-hosted, local-first anime library and streaming app for desktop,
mobile browsers, and Android. A native Blood server serves a Blood WebAssembly web
client, local media, and SQLite state. Optional integrations include AniList and
qBittorrent. AniList and TVmaze supply metadata.

## Project invariants

- This repository is private. Machine-specific deployment paths and service names
  belong in `DEPLOYMENT.md`. Never commit secrets, databases, media, environment
  contents, or library details. Keep application defaults and test fixtures
  portable and fictitious. Do not expose credentials or private user data from
  local `.env`, SQLite, cache, or media files in logs or screenshots.
- Use the Bun version pinned by `packageManager` for the package
  manager, scripts, web bundle, and `bun:test`. Keep those pins aligned when upgrading Bun;
  do not introduce another package manager or test framework.
- `ffmpeg` and `ffprobe` remain external executables discovered on `PATH`.
  Production code must not depend on a machine-specific executable location.
- Treat `dist/` as generated output and never edit or commit it. Edit static PWA
  assets and the migrating service worker in `public/`; `bun run build` compiles
  the Blood WebAssembly client and Vite bundle into `dist/` and the server into
  `build/nanime-server`.
- Keep the server loopback-bound by default. Public deployments require a TLS
  reverse proxy, an exact `NANIME_PUBLIC_ORIGIN`, secure cookies, and explicitly
  trusted proxy handling.

## Architecture and state

- The web and native clients share Blood UI in `blood/client/`, with browser
  media/HLS/upload glue in `blood/web/page/`. The server is in
  `blood/server/`.
- SQLite is the canonical server-side state. Put schema creation and compatible
  migrations in `blood/server/migrations.blood`; existing installations must survive a
  normal process restart and upgrade without losing user state.
- The exception is metadata matches: each library folder's `nanime.json`
  (`blood/server/matches.blood`) says which provider and entry it is, so matches
  travel with the folder. SQLite only caches the fetched payloads
  (`metadata_cache`). Never key matches by folder name in the database again.
- Route playback mutations through the centralized playback mutation/audit path.
  Playback audit entries are immutable and retain actor, origin, previous state,
  next state, session duration, AniList target, and reversion relationships.
  Never repair watched state by bypassing or rewriting that history.
- Upload and mapping changes belong in the immutable library activity log.
  State changes and their activity entries must commit atomically when they are
  part of the same operation.
- Permanent account deletion is the only exception to both logs' immutability:
  erase that user's playback audit entries and anonymize the actor in shared
  library activity. Deactivation keeps both logs intact.
- Manual watched/unwatched state must remain durable. Removing an item from the
  home screen only changes its dismissal state and must not erase progress.
  Season/series operations must use the same per-episode mutation semantics, and
  AniList progress/completion updates must remain consistent with local state.
- Continue Watching exposes at most one current episode per series and advances
  completed episodes to the next unwatched episode. Fully watched shows belong
  in the separate Watched section. Finishing a mapped series should retain the
  AniList score prompt for connected accounts that do not already have a score.
- Episodes can be saved on the device. `blood/client/locals.blood` decides what is
  saved; the web page keeps the files in OPFS and Android in its external files.
  The server replies the app needs to open without the server are kept with them.
- `public/sw.js` is registered only while something is saved. It asks the server
  first and answers from those replies when it is away. With nothing saved it
  removes itself, and it still clears legacy `nanime-app-*` caches without touching
  IndexedDB user data.
- Keep admin-only library operations—uploads, mappings, torrents, transcodes,
  track pruning, deletion, offline artifact preparation, and user provisioning—
  behind the existing authorization boundary.

## Playback

- Preserve both direct HTTP range playback and managed HLS playback. Seeking,
  selected audio, resume offsets, manifest retries, lease ownership, capacity
  release, episode traversal, and cleanup are correctness-sensitive behavior.
- Keep HLS segment production demand-driven and bounded by the configured worker
  capacity. A stopped, replaced, or abandoned player must release its lease and
  processes without disrupting another player's session.
- Timeline scrubbing must retain pointer capture and keep controls visible for
  the entire drag, including vertical movement. Trickplay previews should use
  cached sheets with the frame endpoint as a fallback and must not block normal
  playback.
- Playback diagnostics are opt-in. New diagnostics must be useful when copied,
  avoid private data beyond the selected media path already shown to the user,
  and stay out of the normal viewing experience when disabled.

## Android app

`android/` hosts the shared Blood UI (`blood/client/`) over a native Media3
ExoPlayer surface for both Android phones and Android TV in one APK
(`dev.nanime.android`). Keep platform code in `android/` limited to native glue:
video playback, persistent server/session storage, startup
sign, TV remote key mapping, `nanime://link` deep links, and self-updates.

On Android TV the native session adds `NanimeTV/<version>` alongside
`NanimeAndroid/<version>` to the user agent. `MainActivity` sends Back and
media keys to the app. TV sign-in uses the device flow (`blood/server/devices.blood`):
the TV polls a secret device code while a signed-in phone approves the short
user code at `/link?code=…` or via `nanime://link?code=…`; agent keys can't
approve. Build native Android libraries and APKs with `android/build.sh` (both
`arm64-v8a` and `armeabi-v7a` for release APKs).

## Blood builds

Use Blood 0.0.27 and `git submodule update --init --recursive`. The browser
entry point is in `blood/web/`, the Android one in `blood/android/`. Build with
`bun run build`, `bun run build:server` for the server alone, or `android/build.sh` (arm64 by default). For
32-bit ARM, `--armv7` builds an isolated compiler with the missing target.
For both architectures, use `--release`. See [README.md](README.md#android-app).

## Client and design

- Surfaces are solid black with the `#ec4899` accent; amber (`#fbbf24`) marks
  warnings. Use shared controls from `blood/nako-native/ui`. Headings use
  Bricolage Grotesque, everything else Geist.
- Review UI states with a local build and a fictional library at 1280x800 and
  390x844, not a live server. Art under `blood/assets/preview/` must remain
  strictly fictional. `blood/web/build.sh --sample` adds the synthetic clip.

## Client capabilities

Do not infer mobile or desktop from width, user agent, or PWA display mode.

- Width breakpoints are for available-space layout and typography only.
- Use `(hover: hover) and (pointer: fine)` for mouse/trackpad presentation and
  `(hover: none) and (pointer: coarse)` for touch-first presentation.
- For an interaction, prefer the event's `pointerType`.
- Use `display-mode` only for PWA shell behavior. Handle safe-area insets
  independently on every client.

Landscape phones can cross desktop width breakpoints. In the player, subtitle
typography may scale with width, but desktop control clearance must depend on
hover and pointer capability.

## Security

- Preserve `HttpOnly`, `SameSite=Strict`, secure-by-default cookies, same-origin
  checks, security headers, login throttling, request limits, generic auth
  errors, and restrictive SQLite permissions.
- Only admins may provision users, change mappings, manage downloads, or delete
  media. Account setup uses single-use high-entropy codes; there is no public
  registration.
- Canonicalize and validate media paths before filesystem access.
- Configuration defaults must not contain operator-specific URLs or paths.

## Code quality

- Cyclomatic complexity is an error above 15 across the codebase. Extract
  cohesive helpers instead of suppressing the rule or translating branches into
  harder-to-read expressions.
- Oxlint and the anti-slop plugin are required gates for the tests and web
  bridge TypeScript. In `blood/`, run `blood pkg fetch`, `blood check --all-errors`
  `blood test nanime` and `blood test server`.
  Fix root causes; do not weaken rules, add blanket suppressions, or generate
  abstraction layers that obscure straightforward domain behavior.
- Tests written in Blood are pure: plain data in, a decision out. Anything that needs
  a database, files or a process is a route test in `tests/`.
- Preserve unrelated working-tree changes. Do not edit generated output, local
  operator data, or broad files mechanically when a focused change is enough.

## Commits and pushing

When requested work is ready, commit the relevant changes and push them to the
project's GitHub remote after the required checks pass. The user has authorized
these pushes; do not ask again or leave completed commits local-only. Preserve
unrelated working-tree changes and never force-push shared branches. If a push
fails, resolve it when possible and explicitly report any remaining blocker.

## Verification

For deployment, follow [DEPLOYMENT.md](DEPLOYMENT.md). It records this machine's
service, pinned runtime, verification steps, backups, restart, health checks, and
rollback. The current systemd runtime override is temporary and disappears on
reboot; verify the running executable rather than assuming the shell's Bun is used.

Run `bun run check` and the Blood checks before every commit.
TypeScript and Oxlint must have no findings. Run relevant targeted `bun test`
suites for behavior changes and `bun run build` before release. Tests must be
deterministic, use isolated temporary state, and never depend on an operator's
library, database, network services, or credentials.

Common commands: `bun install`, `bun run dev`, `bun run start`, `bun run check`,
`bun test tests`, and `bun run build`.

No frontend tests: nothing under `blood/web/page/` or `public/` gets a test,
and no browser or UI-driven suites. Cover behavior with `bun test tests`
(after `bun run build:server`), through real routes and real state.
Test-only helpers are `tests/test*.ts`; reuse them before adding more.

Every download (torrent or direct link) goes through `/api/downloads`
(`blood/server/downloads.blood`): torrents are handed to qBittorrent
(`additions.blood`), direct links and HLS streams are fetched by Nanime
(`transfers.blood`) into `.nanime-downloads/` and hard-linked into the show
folder when complete. New sources produce download items; they don't add new
download paths.

Source plugins are Mangayomi JavaScript extensions (`/api/sources`,
`blood/server/sources.blood`). Admins add a repository index link, install anime JS
sources from it, search them and queue episodes from the Find page. Each call
runs QuickJS in its own process, which can only read and write its pipes
(`blood/quickjs/plugin.c`, started by `plugin.blood`), with Mangayomi's bridge
API (`blood/quickjs/prelude.js`: Client, Document/Element, SharedPreferences, crypto and
unpack helpers) and no file, process or private-network access
(`source_web.blood` refuses loopback/private hosts; tests set
`NANIME_SOURCE_ALLOW_PRIVATE_NETWORK=1`). A queued episode is resolved by its
plugin when it starts, since video links expire: a magnet goes to qBittorrent,
anything else downloads like a direct link, with subtitle tracks saved as
`<episode>.<lang>.srt`. Mangayomi's video host extractors (sibnet, VOE,
StreamWish, Filemoon, Mp4upload, ...) are JavaScript ports in
the same file; the Quark/UC drives and GogoCDN answer no videos.
Plugins that need Mangayomi's in-app WebView aren't supported. Route tests use the fictional
repository in `tests/testSourcePlugins.ts`.
