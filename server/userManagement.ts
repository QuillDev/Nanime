import type { UserChange } from "./schemas.ts";
import { createHash, randomBytes } from "node:crypto";
import { database, db, execute, queryOne, UserRowSchema } from "./database.ts";

export function tokenHash(token: string): string {
  return createHash("sha256").update(token).digest("hex");
}

export function validPassword(value: unknown): value is string {
  return typeof value === "string" && value.length >= 15 && value.length <= 256;
}

function signOut(userId: number): void {
  execute(db.deleteFrom("sessions").where("user_id", "=", userId));
  execute(db.deleteFrom("device_logins").where("user_id", "=", userId));
  execute(db.deleteFrom("anilist_oauth_states").where("user_id", "=", userId));
}

const clearLink = { setup_token_hash: null, reset_expires_at: null };

/** A pending invite has no password; a reset of an existing account must still be unexpired at commit. */
export const redeemLink = database.transaction((id: number, token: string, hash: string): boolean => {
  const changed = execute(db.updateTable("users").set({ ...clearLink, password_hash: hash })
    .where("id", "=", id).where("deactivated", "=", 0).where("setup_token_hash", "=", token)
    .where((eb) => eb.or([eb("password_hash", "is", null), eb("reset_expires_at", ">", Date.now())])));
  if (changed === 1) {
    signOut(id);
  }
  return changed === 1;
});

const Account = UserRowSchema.pick({ username: true, deactivated: true });

const changeAccount = database.transaction((id: number, action: UserChange["action"], hash: string | null) => {
  const target = queryOne(db.selectFrom("users").select(["username", "deactivated"])
    .where("id", "=", id).where("password_hash", "is not", null), Account);
  if (target === null || target.username.toLowerCase() === "admin") {
    return new Response("Account unavailable", { status: 409 });
  }
  if (action === "delete") {
    execute(db.deleteFrom("users").where("id", "=", id));
    return Response.json({ setupToken: null });
  }
  if ((action === "reactivate") !== (target.deactivated === 1)) {
    return new Response("Account status changed. Refresh and try again.", { status: 409 });
  }
  const update = db.updateTable("users").where("id", "=", id);
  if (action === "reset") {
    const setupToken = randomBytes(32).toString("base64url");
    execute(update.set({ setup_token_hash: tokenHash(setupToken), reset_expires_at: Date.now() + 3_600_000 }));
    return Response.json({ setupToken }, { headers: { "cache-control": "no-store" } });
  }
  if (action === "password" && hash !== null) {
    execute(update.set({ ...clearLink, password_hash: hash }));
  } else if (action === "deactivate" || action === "reactivate") {
    execute(update.set({ ...clearLink, deactivated: action === "deactivate" ? 1 : 0 }));
  } else {
    return new Response("Invalid account action", { status: 400 });
  }
  signOut(id);
  return Response.json({ setupToken: null });
});

export async function manageUser(req: Request, id: number, stillAdmin: () => boolean): Promise<Response> {
  const { action, password } = await req.json() as UserChange;
  let hash = null;
  if (action === "password") {
    if (!validPassword(password)) {
      return new Response("Password must be 15–256 characters", { status: 400 });
    }
    hash = await Bun.password.hash(password, "argon2id");
  }
  if (!stillAdmin()) {
    return new Response("Forbidden", { status: 403 });
  }
  return changeAccount(id, action, hash);
}
