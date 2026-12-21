# Nanime Rune clients

Nanime's web client and native Android client share Rust/Rune UI in `clients/src/`.
A browser `<video>` element (`hls.js` / native HLS) and Media3 on Android decode
video underneath the Rune controls. On touch devices, shared `nako-rune-ui` text
fields use browser editors for selection, paste, and autofill.

## Web build (production)

From the repo root with Bun 1.4.0, Rust (`wasm32-unknown-unknown`), and
`wasm-bindgen-cli` 0.2.130 on `PATH`:

```sh
bun install --frozen-lockfile
bun run build
```

`bun run build` compiles the Rune WebAssembly module and bundles `clients/web/`
together with `public/` into the root `dist/` directory served by `server/app.ts`.

For a standalone serverless sample bundle (with fictional art in
`clients/assets/preview/` and generated `sample.mp4`), run `./web/build.sh --standalone`
from `clients/` and visit `/?sample`.

## Android phone and TV

From `android/`, run `./build.sh` (with `ANDROID_HOME`, the Android NDK, JDK 21,
and Rust targets `aarch64-linux-android` / `armv7-linux-androideabi` installed)
to build the native Rune Android APK (`./build.sh --release` builds both
`arm64-v8a` and `armeabi-v7a` without the debug sample clip).

## Layout previews

The Linux binary renders fictional fixture scenes for visual verification, not a
desktop network client. Use [nako-cargo](https://github.com/QuillDev/nako/blob/develop/clients/README.md#run-locally) on `PATH` for Cranelift and Kache on x86-64 Linux, or replace `nako-cargo` with `cargo` for stable Rust. Android debug builds use Kache when installed, without switching compilers.

From `clients/`, with a Vulkan device or software driver:

```sh
nako-cargo run --locked -- --scene library --size 1280x800 --snap /tmp/library.png
nako-cargo run --locked -- --scene show --size 390x844 --snap /tmp/show.png
nako-cargo run --locked -- --scene player --size 960x540 --snap /tmp/player.png
```

On headless Linux with Mesa, set `NODEVICE_SELECT=1` if Vulkan device selection fails.

## Startup

On web and Android, the neon sign stays up for at least two seconds while Rune
loads and disappears as soon as the first screen is ready after that. If loading
takes more than four seconds, only the reflection and quiet hum loop.

`assets/startup/sign.webp` is a 10 by 10 sheet of 320 by 224 frames at 25 fps,
read left to right. `sign.wav` is stereo 24 kHz 16-bit PCM. The sound mixes water
with CC0 fluorescent recordings from Freesound:
[EverydaySounds](https://freesound.org/s/125064/),
[bOmbhead](https://freesound.org/s/49590/),
[gilligan_itm](https://freesound.org/s/145119/),
[bolkmar](https://freesound.org/s/500693/) and
[NoiseNoir](https://freesound.org/s/400423/).
