import { expect, test } from "bun:test";
import {
  hlsCapacityAvailable,
  isHlsIdleExpired,
  oldestIdleOnDemandSession,
  oldestLegacyHlsSession,
  reserveHlsPlaybackCapacity,
} from "./hlsCapacity.ts";

const AVAILABLE = {
  activeGlobal: 1,
  activeUser: 1,
  maxGlobal: 4,
  maxUser: 2,
  pendingGlobal: 0,
  pendingUser: 0,
};

test("HLS capacity counts active and pending encoders", () => {
  expect(hlsCapacityAvailable(AVAILABLE)).toBe(true);
  expect(hlsCapacityAvailable({ ...AVAILABLE, pendingUser: 1 })).toBe(false);
  expect(hlsCapacityAvailable({ ...AVAILABLE, activeGlobal: 4 })).toBe(false);
  expect(hlsCapacityAvailable({ ...AVAILABLE, activeGlobal: 2, pendingGlobal: 2 }))
    .toBe(false);
});

test("legacy HLS capacity reclaims the oldest session for only that user", () => {
  const sessions = [
    { id: "managed", lastAccess: 1, legacyAccess: false, userId: 7 },
    { id: "other-user", lastAccess: 2, legacyAccess: true, userId: 8 },
    { id: "newer", lastAccess: 4, legacyAccess: true, userId: 7 },
    { id: "oldest", lastAccess: 3, legacyAccess: true, userId: 7 },
  ];
  expect(oldestLegacyHlsSession(sessions, 7)?.id).toBe("oldest");
});

test("managed playback waits for every stopping encoder needed to free capacity", async () => {
  let attempts = 0;
  let stops = 2;
  const reserved = await reserveHlsPlaybackCapacity({
    managed: true,
    reclaim: () => Promise.resolve(),
    sessions: () => [],
    tryReserve: () => ++attempts === 3,
    userId: 7,
    waitForStopping: () => Promise.resolve(stops-- > 0),
  });
  expect(reserved).toBe(true);
  expect(attempts).toBe(3);
});

test("legacy playback evicts an old session before rejecting a seek", async () => {
  const sessions = [{ lastAccess: 1, legacyAccess: true, userId: 7 }];
  let available = false;
  const reserved = await reserveHlsPlaybackCapacity({
    managed: false,
    reclaim: (session) => {
      sessions.splice(sessions.indexOf(session), 1);
      available = true;
      return Promise.resolve();
    },
    sessions: () => sessions,
    tryReserve: () => available,
    userId: 7,
    waitForStopping: () => Promise.resolve(false),
  });
  expect(reserved).toBe(true);
  expect(sessions).toHaveLength(0);
});

test("on-demand sessions stay alive across 15-minute pauses while live transcodes expire after 1 minute", () => {
  const now = 20 * 60_000;
  expect(isHlsIdleExpired(now - 60_000, now, false)).toBe(true);
  expect(isHlsIdleExpired(now - 59_999, now, false)).toBe(false);
  expect(isHlsIdleExpired(now - 5 * 60_000, now, true)).toBe(false);
  expect(isHlsIdleExpired(now - 15 * 60_000 + 1, now, true)).toBe(false);
  expect(isHlsIdleExpired(now - 15 * 60_000, now, true)).toBe(true);
});

test("idle on-demand eviction picks the oldest idle on-demand session and skips active or live transcode sessions", () => {
  const cutoff = 100_000;
  const sessions = [
    { id: "live-idle", lastAccess: 10_000, onDemand: false, userId: 7 },
    { id: "active-on-demand", lastAccess: 100_001, onDemand: true, userId: 7 },
    { id: "other-oldest", lastAccess: 20_000, onDemand: true, userId: 8 },
    { id: "user-newer", lastAccess: 50_000, onDemand: true, userId: 7 },
    { id: "user-oldest", lastAccess: 30_000, onDemand: true, userId: 7 },
  ];
  expect(oldestIdleOnDemandSession(sessions, cutoff, 7)?.id).toBe("user-oldest");
  expect(oldestIdleOnDemandSession(sessions, cutoff)?.id).toBe("other-oldest");
  expect(oldestIdleOnDemandSession(sessions.slice(0, 2), cutoff)).toBeUndefined();
});

test("hitting the stream limit waits for stopping sessions before evicting an idle on-demand session", async () => {
  const events: string[] = [];
  const sessions = [
    { id: "idle-1", lastAccess: 10, legacyAccess: false, onDemand: true, userId: 7 },
    { id: "idle-2", lastAccess: 20, legacyAccess: false, onDemand: true, userId: 7 },
  ];
  let stops = 1;
  let available = false;
  const reserved = await reserveHlsPlaybackCapacity({
    evictableIdle: () => oldestIdleOnDemandSession(sessions, 100, 7),
    managed: true,
    reclaim: (session) => {
      events.push(`evict:${session.id}`);
      sessions.splice(sessions.indexOf(session), 1);
      available = true;
      return Promise.resolve();
    },
    sessions: () => sessions,
    tryReserve: () => available,
    userId: 7,
    waitForStopping: () => {
      if (stops > 0) {
        stops -= 1;
        events.push("wait-stop");
        return Promise.resolve(true);
      }
      return Promise.resolve(false);
    },
  });
  expect(reserved).toBe(true);
  expect(events).toEqual(["wait-stop", "evict:idle-1"]);
  expect(sessions.map((session) => session.id)).toEqual(["idle-2"]);
});
