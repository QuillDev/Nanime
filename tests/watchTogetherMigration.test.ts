import { afterEach, expect, test } from "bun:test";
import { startLibraryTestServer, type LibraryTestServer } from "./testServer.ts";

let server: LibraryTestServer | null = null;

afterEach(async () => {
  await server?.close();
  server = null;
});

test("a party from before parties had members survives the upgrade", async () => {
  server = await startLibraryTestServer();
  const target = server;
  await target.restart("graceful", () => {
    const database = target.database();
    database.run("DROP TABLE watch_together_members");
    database.run("DROP TABLE watch_together");
    database.run("CREATE TABLE watch_together (id TEXT PRIMARY KEY, host_id INTEGER NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE, host_token TEXT NOT NULL, rel TEXT NOT NULL, position REAL NOT NULL, paused INTEGER NOT NULL, rate REAL NOT NULL, updated_at INTEGER NOT NULL)");
    database.run("INSERT INTO watch_together VALUES ('existing-party', 1, 'example-hash', 'Example/episode.mp4', 42, 1, 1.5, 1000)");
    database.close();
    return Promise.resolve();
  });
  const database = target.database();
  const room = database.query("SELECT rel, position, paused, rate, updated_at, active_at, generation, host_member_id FROM watch_together WHERE id = 'existing-party'").get();
  const broken = database.query("PRAGMA foreign_key_check").all();
  database.close();
  expect(room).toEqual({ rel: "Example/episode.mp4", position: 42, paused: 1, rate: 1.5, updated_at: 1000, active_at: 1000, generation: 1, host_member_id: null });
  expect(broken).toEqual([]);
});
