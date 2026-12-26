# Nanime

Your own self-hosted anime library and streaming app for web, Android, and Android TV. Point it at your media folder and watch anywhere with no subscriptions, no region locks, and no clutter.

![Nanime library home](docs/library.jpg)

![Nanime show page](docs/show.jpg)

## Why Nanime

- **Plays smoothly everywhere.** Streams on desktop browsers, phones, and Android TV with full remote navigation. Direct-plays what your device supports and converts on the fly when it doesn't, with subtitle and audio track switching.
- **Watch together.** Start a party and share an invite link so everyone stays in sync while keeping their own subtitles, audio track, volume, and watch history.
- **Clean library metadata.** Match shows and seasons with AniList or [TVmaze](https://www.tvmaze.com/), optionally sync watch progress to AniList, and organize files right from the admin panel.
- **Downloads built in.** Optionally hook up qBittorrent or install [Mangayomi](https://github.com/kodjodevf/mangayomi) anime sources to search and grab seasons directly into your library.
- **Agent-ready.** Generate an API key in Admin to let assistants like [Nako](https://github.com/QuillDev/nako) search sources and manage downloads for you.

## Get started

- **Self-host the server:** Follow the [setup guide](setup.md) to build and configure Nanime (requires Bun 1.4.0, Rust `wasm32-unknown-unknown`, `wasm-bindgen-cli` 0.2.130, and `ffmpeg`).
- **Android & Android TV:** Download the latest APK from [GitHub Releases](https://github.com/QuillDev/Nanime/releases/latest).
- **Hosted updates:** See the [deployment runbook](DEPLOYMENT.md).

## Attribution & security

TVmaze metadata is adapted under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). See [SECURITY.md](SECURITY.md) to report a vulnerability.
