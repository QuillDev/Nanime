/** Test-only support: temporary state, stand-in tools and waiting. */
import { chmod, mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** A new private directory under the system temporary root, with symbolic links resolved. */
export async function temporaryDirectory(prefix: string): Promise<string> {
  const created = await mkdtemp(join(tmpdir(), prefix));
  return await realpath(created);
}

export async function withTemporaryDirectory<T>(prefix: string, body: (directory: string) => Promise<T>): Promise<T> {
  const directory = await temporaryDirectory(prefix);
  try {
    return await body(directory);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
}

/** Shell scripts that stand in for programs, by name. Returns a PATH that finds them first. */
export async function shimTools(directory: string, scripts: Readonly<Record<string, string>>): Promise<string> {
  const bin = join(directory, "bin");
  await mkdir(bin, { recursive: true });
  for (const [name, script] of Object.entries(scripts)) {
    await writeFile(join(bin, name), `#!/usr/bin/env sh\n${script}\n`);
    await chmod(join(bin, name), 0o755);
  }
  return `${bin}:${process.env["PATH"] ?? ""}`;
}

/** Polls `probe` until it returns a value, failing with `what` after `timeoutMs`. */
export async function waitUntil<T>(what: string, probe: () => Promise<T | undefined>, timeoutMs = 30_000): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await probe();
    if (value !== undefined) {
      return value;
    }
    await Bun.sleep(50);
  }
  throw new Error(`Timed out waiting for ${what}`);
}
