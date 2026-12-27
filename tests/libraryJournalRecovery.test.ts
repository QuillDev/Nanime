import { afterAll, afterEach, expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { link, lstat, mkdir, readdir, readFile, rename, rm, rmdir, symlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { temporaryDirectory } from "./testProcess.ts";
import { startLibraryTestServer, type LibraryTestServer } from "./testServer.ts";

const directory = await temporaryDirectory("nanime-journal-recovery-");
const servers = new Map<string, LibraryTestServer>();

afterEach(async () => {
  await Promise.all([...servers.values()].map((server) => server.close()));
  servers.clear();
});

afterAll(async () => {
  await rm(directory, { recursive: true, force: true });
});

/** The id Nanime gives an entry. */
function entryId(stats: { readonly dev: number; readonly ino: number }): string {
  return createHash("sha256").update(`${String(stats.dev)}:${String(stats.ino)}`).digest("hex").slice(0, 24);
}

interface Recovery {
  readonly status: string;
}

/**
 * Restarts the server over a library that holds `steps` as an operation a crash
 * cut off, and reads what recovery made of it. Omit them to recover again.
 */
async function startupRecovery(name: string, steps?: readonly object[], progress?: readonly (object | null)[] | null): Promise<Recovery> {
  const root = join(directory, name);
  const running = servers.get(name) ?? await startLibraryTestServer(() => Promise.resolve(), { env: { MEDIA_DIR: root } });
  servers.set(name, running);
  await running.restart("crash", () => {
    if (steps !== undefined) {
      const database = running.database();
      database.query("INSERT INTO library_file_operations (id, kind, status, actor_user_id, actor_username, steps, progress, created_at, updated_at) VALUES (?, 'move', 'pending', 1, 'admin', ?, ?, 1, 1)")
        .run(name, JSON.stringify(steps), progress === null || progress === undefined ? null : JSON.stringify(progress));
      database.close();
    }
    return Promise.resolve();
  });
  const database = running.database();
  const row = database.query<{ readonly status: string }, [string]>("SELECT status FROM library_file_operations WHERE id = ?").get(name);
  database.close();
  return { status: row?.status ?? "missing" };
}

/** Whether the server refuses to touch `path` because it waits for recovery. */
async function awaitsRecovery(name: string, path: string): Promise<boolean> {
  const response = await servers.get(name)?.request("/api/media/delete", { method: "POST", json: { paths: [path] } });
  const text = await response?.text() ?? "";
  return response?.status === 423 && text.includes("needs recovery");
}

async function library(name: string, files: Readonly<Record<string, string>>): Promise<string> {
  const root = join(directory, name);
  for (const [path, body] of Object.entries(files)) {
    await mkdir(join(root, ...path.split("/").slice(0, -1)), { recursive: true });
    await writeFile(join(root, ...path.split("/")), body);
  }
  return root;
}

async function idOf(abs: string): Promise<string> {
  return entryId(await lstat(abs));
}

async function exists(abs: string): Promise<boolean> {
  return await lstat(abs)
    .then(() => true)
    .catch(() => false);
}

const STARTED = { state: "started", created: null } as const;
const DONE = { state: "done", created: null } as const;

test("rolls back a completed step when the crash came before the next one", async () => {
  const root = await library("partial-move", { "Show/Season 1/a.mkv": "a", "Show/Season 1/b.mkv": "b", "Show/Misc/keep.txt": "k" });
  const [a, b] = [await idOf(join(root, "Show/Season 1/a.mkv")), await idOf(join(root, "Show/Season 1/b.mkv"))];
  await rename(join(root, "Show/Season 1/a.mkv"), join(root, "Show/Misc/a.mkv"));
  const result = await startupRecovery("partial-move", [
    { kind: "move-file", from: "Show/Season 1/a.mkv", to: "Show/Misc/a.mkv", id: a },
    { kind: "move-file", from: "Show/Season 1/b.mkv", to: "Show/Misc/b.mkv", id: b },
  ], [DONE, null]);
  expect(result).toEqual({ status: "rolled-back" });
  const season = await readdir(join(root, "Show/Season 1"));
  expect(season.toSorted()).toEqual(["a.mkv", "b.mkv"]);
  expect(await readdir(join(root, "Show/Misc"))).toEqual(["keep.txt"]);
});

test("removes a half-made hard link and an unused folder reservation", async () => {
  const root = await library("half-steps", { "Show/a.mkv": "a", "Show/Folder/inside.mkv": "i", "Target/.keep": "" });
  await link(join(root, "Show/a.mkv"), join(root, "Target/a.mkv"));
  await mkdir(join(root, "Target/Folder"));
  const result = await startupRecovery("half-steps", [
    { kind: "move-file", from: "Show/a.mkv", to: "Target/a.mkv", id: await idOf(join(root, "Show/a.mkv")) },
    { kind: "move-folder", from: "Show/Folder", to: "Target/Folder", id: await idOf(join(root, "Show/Folder")) },
  ], [{ state: "started", created: null }, { state: "started", created: await idOf(join(root, "Target/Folder")) }]);
  expect(result.status).toBe("rolled-back");
  expect(await readdir(join(root, "Target"))).toEqual([".keep"]);
  expect(await readFile(join(root, "Show/a.mkv"), "utf8")).toBe("a");
  expect(await readFile(join(root, "Show/Folder/inside.mkv"), "utf8")).toBe("i");
});

test("restores a folder from an interrupted trash and removes its staging folders", async () => {
  const root = await library("trash", { "Show/Season 1/a.mkv": "a" });
  const season = await idOf(join(root, "Show/Season 1"));
  await mkdir(join(root, ".nanime-trash/op/1"), { recursive: true });
  await rename(join(root, "Show/Season 1"), join(root, ".nanime-trash/op/1/Season 1"));
  const result = await startupRecovery("trash", [
    { kind: "mkdir", from: null, to: ".nanime-trash/op" },
    { kind: "mkdir", from: null, to: ".nanime-trash/op/1" },
    { kind: "move-folder", from: "Show/Season 1", to: ".nanime-trash/op/1/Season 1", id: season },
  ], [
    { state: "done", created: await idOf(join(root, ".nanime-trash/op")) },
    { state: "done", created: await idOf(join(root, ".nanime-trash/op/1")) },
    DONE,
  ]);
  expect(result.status).toBe("rolled-back");
  expect(await readFile(join(root, "Show/Season 1/a.mkv"), "utf8")).toBe("a");
  expect(await readdir(join(root, ".nanime-trash"))).toEqual([]);
});

test("leaves ambiguous state untouched and locks it instead of guessing", async () => {
  const root = await library("ambiguous", { "Show/a.mkv": "original", "Target/a.mkv": "someone else's file" });
  const result = await startupRecovery("ambiguous", [{ kind: "move-file", from: "Show/a.mkv", to: "Target/a.mkv", id: "x" }]);
  expect(result).toEqual({ status: "recovery-required" });
  expect(await awaitsRecovery("ambiguous", "Show/a.mkv")).toBe(true);
  expect(await awaitsRecovery("ambiguous", "Target/a.mkv")).toBe(true);
  expect(await readFile(join(root, "Show/a.mkv"), "utf8")).toBe("original");
  expect(await readFile(join(root, "Target/a.mkv"), "utf8")).toBe("someone else's file");
});

test("never moves an unrelated entry that appeared at the target back to the source", async () => {
  const root = await library("foreign-target", { "Show/a.mkv": "original", "Target/keep.txt": "k" });
  const id = await idOf(join(root, "Show/a.mkv"));
  // Interrupted before the step ran; meanwhile something else took the target and the source vanished.
  // Create the unrelated file first so it cannot reuse the source's freed inode (and so its identity).
  await writeFile(join(root, "Target/a.mkv"), "unrelated file");
  await rm(join(root, "Show/a.mkv"));
  const result = await startupRecovery("foreign-target", [{ kind: "move-file", from: "Show/a.mkv", to: "Target/a.mkv", id }], [STARTED]);
  expect(result).toEqual({ status: "recovery-required" });
  expect(await awaitsRecovery("foreign-target", "Show/a.mkv")).toBe(true);
  expect(await awaitsRecovery("foreign-target", "Target/a.mkv")).toBe(true);
  expect(await exists(join(root, "Show/a.mkv"))).toBe(false);
  expect(await readFile(join(root, "Target/a.mkv"), "utf8")).toBe("unrelated file");
});

test("never removes a directory a step didn't prove it created", async () => {
  const root = await library("unproven-mkdir", { "Show/keep.txt": "k" });
  await mkdir(join(root, "Show/New"));
  // The crash came after the step started; the folder may be someone else's.
  const unproven = await startupRecovery("unproven-mkdir", [{ kind: "mkdir", from: null, to: "Show/New" }], [STARTED]);
  expect(unproven.status).toBe("recovery-required");
  expect(await exists(join(root, "Show/New"))).toBe(true);
  // A legacy row without checkpoints is treated the same way.
  const legacyRoot = await library("legacy-mkdir", { "Show/keep.txt": "k" });
  await mkdir(join(legacyRoot, "Show/New"));
  const legacy = await startupRecovery("legacy-mkdir", [{ kind: "mkdir", from: null, to: "Show/New" }], null);
  expect(legacy.status).toBe("recovery-required");
  expect(await exists(join(legacyRoot, "Show/New"))).toBe(true);
});

test("never removes a created folder that was replaced by another one", async () => {
  const root = await library("replaced-mkdir", { "Show/keep.txt": "k" });
  await mkdir(join(root, "Show/New"));
  const created = await idOf(join(root, "Show/New"));
  await rmdir(join(root, "Show/New"));
  await mkdir(join(root, "Show/Spacer"));
  await mkdir(join(root, "Show/New"));
  expect(await idOf(join(root, "Show/New"))).not.toBe(created);
  const result = await startupRecovery("replaced-mkdir", [{ kind: "mkdir", from: null, to: "Show/New" }], [{ state: "done", created }]);
  expect(result.status).toBe("recovery-required");
  expect(await exists(join(root, "Show/New"))).toBe(true);
});

test("ignores steps that never started, whatever is at their paths", async () => {
  const root = await library("not-started", { "Show/a.mkv": "a", "Show/b.mkv": "b", "Target/b.mkv": "unrelated" });
  const [a, b] = [await idOf(join(root, "Show/a.mkv")), await idOf(join(root, "Show/b.mkv"))];
  await rename(join(root, "Show/a.mkv"), join(root, "Target/a.mkv"));
  const result = await startupRecovery("not-started", [
    { kind: "move-file", from: "Show/a.mkv", to: "Target/a.mkv", id: a },
    { kind: "move-file", from: "Show/b.mkv", to: "Target/b.mkv", id: b },
  ], [DONE, null]);
  expect(result).toEqual({ status: "rolled-back" });
  expect(await readFile(join(root, "Show/a.mkv"), "utf8")).toBe("a");
  expect(await readFile(join(root, "Show/b.mkv"), "utf8")).toBe("b");
  expect(await readFile(join(root, "Target/b.mkv"), "utf8")).toBe("unrelated");
});

test("refuses to recover through a folder swapped for a symbolic link", async () => {
  const root = await library("symlink-recovery", { "Show/keep.txt": "k", "Target/a.mkv": "moved" });
  const outside = join(directory, "symlink-recovery-outside");
  await mkdir(outside);
  await writeFile(join(outside, "a.mkv"), "outside file");
  const id = await idOf(join(root, "Target/a.mkv"));
  await rename(join(root, "Target"), join(root, "Target-real"));
  await symlink(outside, join(root, "Target"));
  const result = await startupRecovery("symlink-recovery", [{ kind: "move-file", from: "Show/a.mkv", to: "Target/a.mkv", id }], [DONE]);
  expect(result.status).toBe("recovery-required");
  expect(await readdir(outside)).toEqual(["a.mkv"]);
  expect(await readFile(join(outside, "a.mkv"), "utf8")).toBe("outside file");
  expect(await exists(join(root, "Show/a.mkv"))).toBe(false);
});

test("stays locked until the operator resolves the ambiguity, then rolls back on the next start", async () => {
  const root = await library("operator", { "Show/a.mkv": "a", "Target/keep.txt": "k" });
  const id = await idOf(join(root, "Show/a.mkv"));
  await link(join(root, "Show/a.mkv"), join(root, "Target/a.mkv"));
  await rename(join(root, "Show/a.mkv"), join(root, "Show/a-renamed-by-someone.mkv"));
  const steps = [{ kind: "move-file", from: "Show/a.mkv", to: "Target/a.mkv", id }];
  // Our file is at the target, but the source name is taken... by the same
  // file under another name, so the source path is free: it moves back.
  const recovered = await startupRecovery("operator", steps, [STARTED]);
  expect(recovered.status).toBe("rolled-back");
  expect(await readFile(join(root, "Show/a.mkv"), "utf8")).toBe("a");

  const blockedRoot = await library("operator-blocked", { "Show/a.mkv": "a", "Target/keep.txt": "k" });
  const blockedId = await idOf(join(blockedRoot, "Show/a.mkv"));
  await rename(join(blockedRoot, "Show/a.mkv"), join(blockedRoot, "Target/a.mkv"));
  await writeFile(join(blockedRoot, "Show/a.mkv"), "a new file took the old name");
  const blockedSteps = [{ kind: "move-file", from: "Show/a.mkv", to: "Target/a.mkv", id: blockedId }];
  const blocked = await startupRecovery("operator-blocked", blockedSteps, [DONE]);
  const stillBlocked = await startupRecovery("operator-blocked");
  expect(blocked.status).toBe("recovery-required");
  expect(stillBlocked.status).toBe("recovery-required");
  expect(await readFile(join(blockedRoot, "Show/a.mkv"), "utf8")).toBe("a new file took the old name");
  expect(await readFile(join(blockedRoot, "Target/a.mkv"), "utf8")).toBe("a");
  // The operator moves the newcomer aside; the next start finishes the rollback.
  await rename(join(blockedRoot, "Show/a.mkv"), join(blockedRoot, "Show/newcomer.mkv"));
  expect(await startupRecovery("operator-blocked")).toEqual({ status: "rolled-back" });
  expect(await readFile(join(blockedRoot, "Show/a.mkv"), "utf8")).toBe("a");
  expect(await readFile(join(blockedRoot, "Show/newcomer.mkv"), "utf8")).toBe("a new file took the old name");
});


test("rmdir recovery keeps a foreign replacement locked rather than claiming restoration", async () => {
  const name = "rmdir-replacement";
  const root = await library(name, { "keep.txt": "keep" });
  await mkdir(join(root, "Empty"));
  const id = await idOf(join(root, "Empty"));
  await rename(join(root, "Empty"), join(root, "Original"));
  await mkdir(join(root, "Empty"));
  const foreign = await idOf(join(root, "Empty"));
  const result = await startupRecovery(name, [{ kind: "rmdir", from: null, to: "Empty", id }], [DONE]);
  expect(result).toEqual({ status: "recovery-required" });
  expect(await awaitsRecovery(name, "Empty")).toBe(true);
  expect(await idOf(join(root, "Empty"))).toBe(foreign);
  expect(await readFile(join(root, "keep.txt"), "utf8")).toBe("keep");
});

for (const kind of ["mkdir", "rmdir"] as const) {
  test(`${kind} recovery never touches a relocated parent outside the root`, async () => {
    const name = `relocated-${kind}`;
    const root = await library(name, { "Parent/keep.txt": "keep" });
    await mkdir(join(root, "Parent/New"));
    const id = await idOf(join(root, "Parent/New"));
    const outside = join(directory, `${name}-outside`);
    await rename(join(root, "Parent"), outside);
    if (kind === "rmdir") {
      await rmdir(join(outside, "New"));
    }
    await symlink(outside, join(root, "Parent"));
    const result = await startupRecovery(name, [{ kind, from: null, to: "Parent/New", id }], [{ state: "done", created: id }]);
    expect(result).toEqual({ status: "recovery-required" });
  expect(await awaitsRecovery(name, "Parent/New")).toBe(true);
    expect(await exists(join(outside, "New"))).toBe(kind === "mkdir");
    expect(await readFile(join(outside, "keep.txt"), "utf8")).toBe("keep");
  });
}
