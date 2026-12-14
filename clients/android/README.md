# Android preview

The `nanime preview` debug APK installs alongside the regular app on Android 10+
phones and Android TV. It uses the shared Rune UI over a native Media3 ExoPlayer
surface. No WebView, updater, link handler or release credentials.

Build on Linux or macOS with Python 3, FFmpeg (drawtext, libx264 and AAC),
JDK 21 (`JAVA_HOME`), the Android SDK
(`ANDROID_HOME`, platform 37, build-tools 36.1.0, NDK 29.0.14206865), and rustup.
From this directory:

```sh
rustup target add aarch64-linux-android
./build.sh
```

For an x86_64 emulator, add `x86_64-linux-android` and run `./build.sh x86_64`.
The script uses the repo's Gradle wrapper, the locked Rune Kotlin sources and
an isolated Cargo target directory. Find the single-ABI APK under
`build/outputs/apk/debug/`. Building doesn't install it or contact a media server.

Try the sample library without entering an address. The build runs `../sample.sh`
and bundles its fictional clip. ExoPlayer reads only the APK asset for this mode.
It does not use a session, fetch captions or fall back to a network source.

For server playback, use an isolated Nanime server with fictional data. Enter a
bare HTTPS origin (no path). Debug builds also accept HTTP on `localhost`, `127.0.0.1`
and the emulator's `10.0.2.2` host alias. Use TLS if the server issues secure cookies.
Requests, artwork, captions, streams and HLS segments share a single in-memory
session. Redirects are disabled. Sign in again after the activity is destroyed.
Playback can write watch progress and preferences on the selected server.

Use touch or the D-pad and center button. Back goes through Rune as Escape.
Leaving the app releases the decoder and stream lease. Returning prepares the
same episode paused at the last position. The sample is the only offline video.
