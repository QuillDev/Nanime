# Nanime agent guide

Nanime is a self-hosted, local-first anime library and streaming app for desktop,
mobile browsers, and Android. Bun/Elysia serves a Rune (Rust/WebAssembly) web
client, local media, and SQLite state. Optional integrations include AniList and
qBittorrent. AniList and TVmaze supply metadata.

## Project invariants

- This repository is private. Machine-specific deployment paths and service names
  belong in `DEPLOYMENT.md`. Never commit secrets, databases, media, environment
  contents, or library details. Keep application defaults and test fixtures
  portable and fictitious. Do not expose credentials or private user data from
  local `.env`, SQLite, cache, or media files in logs or screenshots.
- Use the Bun version pinned by `packageManager` and CI for the runtime, package
  manager, scripts, and `bun:test`. Keep those pins aligned when upgrading Bun;
  do not introduce another package manager or test framework.
- `ffmpeg` and `ffprobe` remain external executables discovered on `PATH`.
  Production code must not depend on a machine-specific executable location.
- Treat `dist/` as generated output and never edit or commit it. Edit static PWA
  assets and the migrating service worker in `public/`; `bun run build` compiles
  the Rune WebAssembly client and Vite bundle into `dist/`.
- Keep the server loopback-bound by default. Public deployments require a TLS
  reverse proxy, an exact `NANIME_PUBLIC_ORIGIN`, secure cookies, and explicitly
  trusted proxy handling.

## Architecture and state

- The web and native clients share Rust/Rune UI in `clients/src/`, with browser
  media/HLS/upload glue in `clients/web/`. Keep shared server/client contracts in
  `shared/`.
- SQLite is the canonical server-side state. Put schema creation and compatible
  migrations in `server/database.ts`; existing installations must survive a
  normal process restart and upgrade without losing user state.
- The exception is metadata matches: each library folder's `nanime.json`
  (`server/folderMetadata.ts`) says which provider and entry it is, so matches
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
- `public/sw.js` is a migrating service worker that clears legacy `nanime-app-*`
  app-shell caches and unregisters itself without touching IndexedDB user data.
  Server-side offline media endpoints remain intact.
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

`android/` hosts the shared Rust/Rune UI (`clients/src/`) over a native Media3
ExoPlayer surface for both Android phones and Android TV in one APK
(`dev.nanime.android`). Keep platform code in `android/` limited to native glue:
video playback, persistent server/session storage, startup
sign, TV remote key mapping, `nanime://link` deep links, and self-updates.

On Android TV the native session adds `NanimeTV/<version>` alongside
`NanimeAndroid/<version>` to the user agent, and `MainActivity` maps
`KEYCODE_DPAD_CENTER` to `KEYCODE_ENTER` while `RuneActivity` forwards Back to
Rune as `Key::Escape`. TV sign-in uses the device flow
(`server/deviceLogins.ts`, `clients/src/auth.rs`, `clients/src/profile/tv.rs`):
the TV polls a secret device code while a signed-in phone approves the short
user code at `/link?code=…` or via `nanime://link?code=…`; agent keys can't
approve. Build native Android libraries and APKs with `android/build.sh` (both
`arm64-v8a` and `armeabi-v7a` for release APKs).

## Blood clients

`blood/` and `android-blood/` are a second version of the web and Android clients,
written in Blood on `blood/nako-native`. The Rune clients are still the ones that
ship. Shared app code is in `blood/client/`, the browser page in `blood/web/`, and
the Android entry point in `blood/android/`. Use Blood 0.0.24 and run
`git submodule update --init --recursive` first. Build with `blood/web/build.sh`
(into `blood/web/dist`) and `android-blood/build.sh` (arm64 by default). For 32-bit
ARM on Android 11 or newer, pass `--armv7` and set `BLOOD` to a patched compiler
with the `android-armv7` target. Stock 0.0.24 lacks that target. In `blood/`, run
`blood check --all-errors` and `blood test nanime`. CI checks the page's TypeScript
but not the Blood code.

## Client and design

- Surfaces are solid black with the `#ec4899` accent; amber (`#fbbf24`) marks
  warnings. Use shared `QuillDev/nako-rune-ui` controls (`Modal`, `dropdown`,
  `TextInput`, `slide_to_confirm`). Headings use Bricolage Grotesque, everything
  else Geist.
- Review UI states with headless Rune renders, not a live server: from `clients/`,
  run `nako-cargo run --locked -- --scene <name> --size 1280x800 --snap /tmp/<name>.png`
  (use `--size 390x844` for phones). Substitute `cargo` if [nako-cargo](clients/README.md#layout-previews)
  is unavailable. All fixture data and art under
  `clients/assets/preview/` must remain strictly fictional.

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
- Oxlint and the anti-slop plugin are required gates for server, shared, and web
  bridge TypeScript; `cargo fmt --check` and `cargo check --locked` gate Rust.
  Fix root causes; do not weaken rules, add blanket suppressions, or generate
  abstraction layers that obscure straightforward domain behavior.
- Keep browser-only code out of server modules and Node/Bun-only code out of the
  client. Shared contracts and pure playback rules belong in `shared/` when both
  sides genuinely consume them.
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

Run `bun run check` and `cd clients && cargo fmt --check` before every commit.
TypeScript and Oxlint must have no findings. Run relevant targeted `bun test`
suites for behavior changes and `bun run build` before release. Tests must be
deterministic, use isolated temporary state, and never depend on an operator's
library, database, network services, or credentials.

Common commands: `bun install`, `bun run dev`, `bun run start`, `bun run check`,
`bun test`, and `bun run build`.

No frontend tests: nothing under `clients/` or `public/` gets a test,
and no browser or UI-driven suites. Cover behavior with `bun test` in
`server/` and `shared/`, through real routes and real state where possible.
Test-only helpers live in `server/test*.ts` (`testProcess.ts`, `testFetch.ts`,
`testMedia.ts`, `testSource.ts`, `libraryFilesTestServer.ts`); reuse them before adding more.

Every download (torrent or direct link) goes through `/api/downloads`
(`server/downloads.ts`): torrents are handed to qBittorrent
(`torrentDownloads.ts`), direct links and HLS streams are fetched by Nanime
(`fileDownloads.ts`) into `.nanime-downloads/` and hard-linked into the show
folder when complete. New sources produce download items; they don't add new
download paths.

Source plugins are Mangayomi JavaScript extensions (`/api/sources`,
`server/sources.ts`). Admins add a repository index link, install anime JS
sources from it, search them and queue episodes from the Find page. Each call
runs in a fresh QuickJS sandbox (`sourceRuntime.ts`) with Mangayomi's bridge
API (`sourcePrelude.ts`: Client, Document/Element, SharedPreferences, crypto and
unpack helpers) and no file, process or private-network access
(`sourceHttp.ts` refuses loopback/private hosts; tests set
`NANIME_SOURCE_ALLOW_PRIVATE_NETWORK=1`). A queued episode is resolved by its
plugin when it starts, since video links expire: a magnet goes to qBittorrent,
anything else downloads like a direct link, with subtitle tracks saved as
`<episode>.<lang>.srt`. Mangayomi's video host extractors (sibnet, VOE,
StreamWish, Filemoon, Mp4upload, ...) are JavaScript ports in
`sourceExtractors.ts`; the Quark/UC drives and GogoCDN answer no videos.
Plugins that need Mangayomi's in-app WebView aren't supported. Route tests use the fictional
repository in `server/testSourcePlugins.ts`.
