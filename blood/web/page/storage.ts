/** What this browser keeps for the app: unsent saves, and this tab's watch party. */
import { z } from "zod";

export const recall = z.object({ op: z.literal("recall"), user: z.number() });
export const keep = z.object({ op: z.literal("keep"), user: z.number(), items: z.string().nullable(), retire: z.boolean() });
export const partyRecall = z.object({ op: z.literal("partyRecall"), user: z.number() });
export const partyTicket = z.object({ op: z.literal("partyTicket") });
export const partyKeep = z.object({ op: z.literal("partyKeep"), user: z.number(), value: z.string().nullable() });

const membership = z.object({
  id: z.string().regex(/^[\w-]{32}$/u), memberToken: z.string().regex(/^[\w-]{43}$/u),
  connectionId: z.string(), incarnation: z.int().min(1).max(Number.MAX_SAFE_INTEGER - 1),
});
type Membership = z.infer<typeof membership>;
type Ticket = Omit<Membership, "id">;

// The same keys the Rune client uses, so unsent saves and the party survive the change.
const savesKey = (user: number): string => `nanime-pending-progress-v1:${String(user)}`;
const olderKey = (user: number): string => `nanime.offline.playback-outbox.${String(user)}`;
const partyKey = (user: number): string => `nanime-party:${String(user)}`;

function put(store: Storage, key: string, value: string | null): void {
  if (value === null) {
    store.removeItem(key);
  } else {
    store.setItem(key, value);
  }
}

export function keepSaves({ user, items, retire }: z.infer<typeof keep>): void {
  try {
    put(localStorage, savesKey(user), items);
    if (retire) {
      localStorage.removeItem(olderKey(user));
    }
  } catch {
    // Without storage, saves last as long as the page.
  }
}

export function recallSaves(user: number): string {
  try {
    return JSON.stringify({ recalled: user, items: localStorage.getItem(savesKey(user)), older: localStorage.getItem(olderKey(user)) });
  } catch {
    return JSON.stringify({ recalled: user, items: null, older: null });
  }
}

/** A random id. crypto.randomUUID needs HTTPS, which a server at home may not have. */
function connection(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  const hex = Array.from(bytes, (byte, i) => {
    if (i === 6) {
      return (byte % 16 + 64).toString(16);
    }
    return (i === 8 ? byte % 64 + 128 : byte).toString(16).padStart(2, "0");
  }).join("");
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join("-");
}

export function ticket(): Ticket {
  const secret = String.fromCodePoint(...crypto.getRandomValues(new Uint8Array(32)));
  return { memberToken: btoa(secret).replaceAll("+", "-").replaceAll("/", "_").replace("=", ""), connectionId: connection(), incarnation: 1 };
}

export function keepParty({ user, value }: z.infer<typeof partyKeep>): void {
  try {
    put(sessionStorage, partyKey(user), value);
  } catch {
    // Without storage, a reload leaves the party.
  }
}

function savedParty(user: number): Membership | null {
  try {
    const stored = sessionStorage.getItem(partyKey(user)) ?? "null";
    const kept = membership.safeParse(JSON.parse(stored));
    return kept.success ? { ...kept.data, connectionId: connection(), incarnation: kept.data.incarnation + 1 } : null;
  } catch {
    return null;
  }
}

/** An invite in the address is used once, so a reload after leaving doesn't join again. */
function takeInvite(): string | null {
  const address = new URL(location.href);
  if (!address.searchParams.has("watch")) {
    return null;
  }
  const invite = address.href;
  address.searchParams.delete("watch");
  history.replaceState(history.state, "", `${address.pathname}${address.search}${address.hash}`);
  return invite;
}

export function recallParty(user: number): string {
  return JSON.stringify({ party: { saved: savedParty(user), invite: takeInvite(), ticket: ticket() } });
}
