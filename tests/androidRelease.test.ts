import { afterEach, expect, test } from "bun:test";
import { rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { temporaryDirectory } from "./testProcess.ts";
import { startLibraryTestServer, statusOf, type LibraryTestServer } from "./testServer.ts";

const APK = new Uint8Array([0x50, 0x4B, 0x03, 0x04, 1, 2, 3, 4]);
let server: LibraryTestServer | null = null;
let directory = "";

afterEach(async () => {
  await server?.close();
  server = null;
  await rm(directory, { recursive: true, force: true });
});

test("a published app update is described and downloadable, and a broken one isn't offered", async () => {
  directory = await temporaryDirectory("nanime-android-release-");
  const target = await startLibraryTestServer(undefined, { env: { NANIME_ANDROID_RELEASE_DIR: directory } });
  server = target;
  const publish = (sizeBytes: number): Promise<void> =>
    writeFile(join(directory, "android-release.json"), JSON.stringify({ versionCode: 12, versionName: "0.1.12", sha256: "a".repeat(64), sizeBytes }));
  expect(await statusOf(target.request("/api/android/release"))).toBe(404);

  await writeFile(join(directory, "nanime.apk"), APK);
  await publish(APK.length);
  const release = await target.request("/api/android/release");
  expect(await release.json()).toEqual({ versionCode: 12, versionName: "0.1.12", sha256: "a".repeat(64), sizeBytes: APK.length, apkUrl: "/android/nanime.apk" });
  const apk = await target.request("/android/nanime.apk");
  expect(apk.headers.get("content-type")).toBe("application/vnd.android.package-archive");
  expect(new Uint8Array(await apk.arrayBuffer())).toEqual(APK);
  expect(await statusOf(target.request("/api/android/release", { method: "POST" }))).toBe(405);
  expect(await statusOf(target.request("/android/nanime.apk", { cookie: null }))).toBe(401);

  await publish(999);
  expect(await statusOf(target.request("/android/nanime.apk"))).toBe(404);
});
