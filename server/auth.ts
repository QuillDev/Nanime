import { manageUser, redeemLink, tokenHash, validPassword } from "./userManagement.ts";
import { randomBytes, timingSafeEqual } from "node:crypto";
import { agentKeyUser } from "./agentKeys.ts";
import { deviceLoginResponse } from "./deviceLogins.ts";
import { db, execute, queryOne, queryRows, sql, UserRowSchema } from "./database.ts";
import type { AuthUser } from "../shared/types.ts";
import { isPreferredAudioLanguage } from "../shared/audioLanguage.ts";
import { z } from "zod";

export type { AuthUser } from "../shared/types.ts";

const SESSION_COOKIE = "nanime_session";
const SESSION_LIFETIME_MS = 30 * 24 * 60 * 60 * 1000;
const LOGIN_WINDOW_MS = 15 * 60 * 1000;
const LOGIN_ATTEMPT_LIMIT = 5;
const CLIENT_ATTEMPT_LIMIT = 50;
const MAX_ATTEMPT_KEYS = 10_000;
const SECURE_COOKIES = process.env["NANIME_SECURE_COOKIES"] !== "false";
const DUMMY_PASSWORD_HASH = Bun.password.hashSync(randomBytes(32), "argon2id");

const UserFieldsSchema = UserRowSchema.omit({ created_at: true, deactivated: true });
type UserRow = z.infer<typeof UserFieldsSchema>;
const USER_COLUMNS = ["users.id", "users.username", "users.password_hash", "users.setup_token_hash", "users.is_admin",
  "users.reset_expires_at", "users.preferred_audio_language"] as const;

interface Credentials {
  readonly username?: unknown;
  readonly password?: unknown;
  readonly setupToken?: unknown;
}

interface LoginAttempts {
  readonly count: number;
  readonly resetAt: number;
}

const loginAttempts = new Map<string, LoginAttempts>();

function findUser(username: string): UserRow | null {
  return queryOne(db.selectFrom("users").select(USER_COLUMNS).where("deactivated", "=", 0).where("username", "=", username), UserFieldsSchema);
}
function findSessionUser(sessionHash: string, now: number): UserRow | null {
  return queryOne(db.selectFrom("sessions").innerJoin("users", "users.id", "sessions.user_id").select(USER_COLUMNS)
    .where("users.deactivated", "=", 0).where("sessions.token_hash", "=", sessionHash).where("sessions.expires_at", ">", now), UserFieldsSchema);
}
function insertSession(sessionHash: string, userId: number, now: number): void {
  execute(db.insertInto("sessions").values({ token_hash: sessionHash, user_id: userId, expires_at: now + SESSION_LIFETIME_MS, created_at: now }));
}
function findUserById(id: number): UserRow | null {
  return queryOne(db.selectFrom("users").select(USER_COLUMNS).where("deactivated", "=", 0).where("id", "=", id), UserFieldsSchema);
}
execute(db.deleteFrom("sessions").where("expires_at", "<=", Date.now()));

function publicUser(row: UserRow): AuthUser {
  return {
    id: row.id,
    username: row.username,
    isAdmin: row.is_admin === 1,
    preferredAudioLanguage: isPreferredAudioLanguage(row.preferred_audio_language)
      ? row.preferred_audio_language
      : null,
  };
}

async function updatePlaybackPreferences(req: Request, user: AuthUser): Promise<Response> {
  const body = (await req.json().catch(() => null)) as { readonly audioLanguage?: unknown } | null;
  const audioLanguage = body?.audioLanguage;
  if (audioLanguage !== null && !isPreferredAudioLanguage(audioLanguage)) {
    return new Response("Choose a supported audio language", { status: 400 });
  }
  execute(db.updateTable("users").set({ preferred_audio_language: audioLanguage }).where("id", "=", user.id));
  return Response.json({ ...user, preferredAudioLanguage: audioLanguage });
}

function cookieValue(req: Request): string | null {
  const cookie = req.headers.get("cookie") ?? "";
  const prefix = `${SESSION_COOKIE}=`;
  const item = cookie.split(";").map((part) => part.trim()).find((part) => part.startsWith(prefix));
  return item?.slice(prefix.length) ?? null;
}

function sessionCookie(token: string, maxAge: number): string {
  const secure = SECURE_COOKIES ? "; Secure" : "";
  return `${SESSION_COOKIE}=${token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=${String(maxAge)}; Priority=High${secure}`;
}

function sessionForUser(userId: number): Response {
  const user = findUserById(userId);
  return user === null ? Response.json({ status: "expired" }) : createSession(user, { status: "approved", user: publicUser(user) });
}

function createSession(user: UserRow, body: unknown = publicUser(user)): Response {
  const token = randomBytes(32).toString("base64url");
  const now = Date.now();
  insertSession(tokenHash(token), user.id, now);
  return Response.json(body, {
    headers: { "set-cookie": sessionCookie(token, SESSION_LIFETIME_MS / 1000) },
  });
}

export function createSessionRedirect(userId: number, location: string): Response {
  const user = findUserById(userId);
  if (user === null) {
    return Response.redirect(`${location}?anilist=account-missing`, 303);
  }
  const token = randomBytes(32).toString("base64url");
  const now = Date.now();
  insertSession(tokenHash(token), user.id, now);
  return new Response(null, {
    status: 303,
    headers: {
      location,
      "set-cookie": sessionCookie(token, SESSION_LIFETIME_MS / 1000),
    },
  });
}

async function credentials(req: Request): Promise<Credentials | null> {
  return (await req.json().catch(() => null)) as Credentials | null;
}

function validUsername(value: unknown): value is string {
  return typeof value === "string" && /^[\p{L}\p{N}_-]{2,32}$/u.test(value);
}

function validLoginPassword(value: unknown): value is string {
  return typeof value === "string" && value.length > 0 && value.length <= 256;
}

function validSetupToken(value: unknown): value is string {
  return typeof value === "string" && value.length <= 256;
}

export function authenticatedUser(req: Request): AuthUser | null {
  const token = cookieValue(req);
  if (token === null) {
    return req.headers.has("cookie") ? null : agentKeyUser(req);
  }
  const row = findSessionUser(tokenHash(token), Date.now());
  return row === null ? null : publicUser(row);
}

function attemptKeys(clientAddress: string, username: string): readonly [string, string] {
  return [`client:${clientAddress}`, `account:${clientAddress}\0${username.toLocaleLowerCase()}`];
}

function isRateLimited(key: string, limit: number): boolean {
  const attempt = loginAttempts.get(key);
  if (attempt === undefined) {
    return false;
  }
  if (attempt.resetAt <= Date.now()) {
    loginAttempts.delete(key);
    return false;
  }
  return attempt.count >= limit;
}

function recordFailure(keys: readonly string[]): void {
  for (const key of keys) {
    const previous = loginAttempts.get(key);
    loginAttempts.set(key, previous === undefined || previous.resetAt <= Date.now()
      ? { count: 1, resetAt: Date.now() + LOGIN_WINDOW_MS }
      : { ...previous, count: previous.count + 1 });
  }
  if (loginAttempts.size > MAX_ATTEMPT_KEYS) {
    const oldest = loginAttempts.keys().next().value;
    if (oldest !== undefined) {
      loginAttempts.delete(oldest);
    }
  }
}

function attemptsExceeded(keys: readonly [string, string]): boolean {
  return isRateLimited(keys[0], CLIENT_ATTEMPT_LIMIT) ||
    isRateLimited(keys[1], LOGIN_ATTEMPT_LIMIT);
}

function clearAttempts(keys: readonly string[]): void {
  for (const key of keys) {
    loginAttempts.delete(key);
  }
}

function tokenMatches(value: string, expectedHash: string): boolean {
  const actual = Buffer.from(tokenHash(value), "hex");
  const expected = Buffer.from(expectedHash, "hex");
  return actual.byteLength === expected.byteLength && timingSafeEqual(actual, expected);
}

async function setupPassword(req: Request, clientAddress: string): Promise<Response> {
  const body = await credentials(req);
  if (
    body === null ||
    !validUsername(body.username) ||
    !validPassword(body.password) ||
    !validSetupToken(body.setupToken)
  ) {
    return new Response("Password must be 15–256 characters", {
      status: 400,
    });
  }
  const keys = attemptKeys(clientAddress, body.username);
  if (attemptsExceeded(keys)) {
    return new Response("Too many attempts; try again later", { status: 429 });
  }
  const user = findUser(body.username);
  if (
    user === null ||
    (user.password_hash !== null && (user.reset_expires_at ?? 0) <= Date.now()) ||
    user.setup_token_hash === null ||
    !tokenMatches(body.setupToken, user.setup_token_hash)
  ) {
    recordFailure(keys);
    return new Response("Invalid account or setup code", { status: 401 });
  }
  const hash = await Bun.password.hash(body.password, "argon2id");
  if (!redeemLink(user.id, user.setup_token_hash, hash)) {
    return new Response("Password setup is no longer available", { status: 409 });
  }
  clearAttempts(keys);
  return createSession({ ...user, password_hash: hash, setup_token_hash: null });
}

async function login(req: Request, clientAddress: string): Promise<Response> {
  const body = await credentials(req);
  if (body === null || !validUsername(body.username) || !validLoginPassword(body.password)) {
    return new Response("Invalid username or password", { status: 401 });
  }
  const keys = attemptKeys(clientAddress, body.username);
  if (attemptsExceeded(keys)) {
    return new Response("Too many attempts; try again later", { status: 429 });
  }
  const user = findUser(body.username);
  const hash = user?.password_hash ?? DUMMY_PASSWORD_HASH;
  const valid = await Bun.password.verify(body.password, hash);
  if (!valid || user === null || user.password_hash === null || findUserById(user.id)?.password_hash !== hash) {
    recordFailure(keys);
    return new Response("Invalid username or password", { status: 401 });
  }
  clearAttempts(keys);
  return createSession(user);
}

function logout(req: Request): Response {
  const token = cookieValue(req);
  if (token !== null) {
    execute(db.deleteFrom("sessions").where("token_hash", "=", tokenHash(token)));
  }
  return new Response(null, {
    status: 204,
    headers: { "set-cookie": sessionCookie("", 0) },
  });
}

export function authResponse(
  pathname: string,
  req: Request,
  clientAddress: string,
): Response | Promise<Response> | null {
  if (pathname === "/api/auth/me" && req.method === "GET") {
    return Response.json(authenticatedUser(req));
  }
  if (pathname === "/api/auth/setup" && req.method === "POST") {
    return setupPassword(req, clientAddress);
  }
  if (pathname === "/api/auth/login" && req.method === "POST") {
    return login(req, clientAddress);
  }
  const deviceLogin = deviceLoginResponse(pathname, req, { clientAddress, user: authenticatedUser(req), sessionFor: sessionForUser });
  if (deviceLogin !== null) {
    return deviceLogin;
  }
  if (pathname === "/api/auth/logout" && req.method === "POST") {
    return logout(req);
  }
  if (pathname === "/api/auth/preferences" && req.method === "PUT") {
    const user = authenticatedUser(req);
    return user === null
      ? new Response("Unauthorized", { status: 401 })
      : updatePlaybackPreferences(req, user);
  }
  return pathname.startsWith("/api/auth/")
    ? new Response("Method not allowed", { status: 405 })
    : null;
}

const UserSetupRowSchema = z.object({ password_set: z.number() });
const UserListRowSchema = UserRowSchema.pick({ id: true, username: true, is_admin: true, deactivated: true }).extend({ password_set: z.number() });

export function usersResponse(
  req: Request,
  user: AuthUser,
  requestedUserId: number | null = null,
): Response | Promise<Response> {
  if (!user.isAdmin) {
    return new Response("Forbidden", { status: 403 });
  }
  if (requestedUserId !== null) {
    if (req.method === "PUT") {
      if (!Number.isSafeInteger(requestedUserId) || requestedUserId <= 0 || requestedUserId === user.id) {
        return new Response("Account unavailable", { status: 409 });
      }
      return manageUser(req, requestedUserId, () => authenticatedUser(req)?.id === user.id);
    }
    if (req.method === "POST") {
      return replaceInvite(requestedUserId);
    }
    return req.method === "DELETE"
      ? cancelProvision(requestedUserId, user.id)
      : new Response("Method not allowed", { status: 405 });
  }
  if (req.method === "GET") {
    const rows = queryRows(sql`
      SELECT id, username, is_admin, deactivated, password_hash IS NOT NULL AS password_set
      FROM users ORDER BY username COLLATE NOCASE
    `, UserListRowSchema);
    return Response.json(rows.map((row) => ({
      id: row.id,
      username: row.username,
      isAdmin: row.is_admin === 1,
      passwordSet: row.password_set === 1,
      deactivated: row.deactivated === 1,
    })));
  }
  return req.method === "POST"
    ? provisionUser(req)
    : new Response("Method not allowed", { status: 405 });
}

function replaceInvite(userId: number): Response {
  if (!Number.isSafeInteger(userId) || userId <= 0) {
    return new Response("Invalid user ID", { status: 400 });
  }
  const setupToken = randomBytes(24).toString("base64url");
  const changed = execute(db.updateTable("users").set({ setup_token_hash: tokenHash(setupToken) })
    .where("id", "=", userId).where("password_hash", "is", null));
  return changed === 1
    ? Response.json({ setupToken })
    : new Response("This invite is no longer pending", { status: 409 });
}

function cancelProvision(userId: number, currentUserId: number): Response {
  if (!Number.isInteger(userId) || userId <= 0) {
    return new Response("Invalid user ID", { status: 400 });
  }
  if (userId === currentUserId) {
    return new Response("Cannot cancel your own account", { status: 409 });
  }
  const target = queryOne(sql`SELECT password_hash IS NOT NULL AS password_set FROM users WHERE id = ${userId}`, UserSetupRowSchema);
  if (target === null) {
    return new Response("User not found", { status: 404 });
  }
  if (target.password_set === 1) {
    return new Response("Only pending provisions can be cancelled", { status: 409 });
  }
  execute(db.deleteFrom("users").where("id", "=", userId).where("password_hash", "is", null));
  return new Response(null, { status: 204 });
}

async function provisionUser(req: Request): Promise<Response> {
  const body = (await req.json().catch(() => null)) as {
    readonly username?: unknown;
    readonly isAdmin?: unknown;
  } | null;
  if (body === null || !validUsername(body.username) || typeof body.isAdmin !== "boolean") {
    return new Response("Invalid user", { status: 400 });
  }
  try {
    const setupToken = randomBytes(24).toString("base64url");
    execute(db.insertInto("users").values({ username: body.username, setup_token_hash: tokenHash(setupToken), is_admin: body.isAdmin ? 1 : 0, created_at: Date.now() }));
    return Response.json({ setupToken }, { status: 201 });
  } catch {
    return new Response("Username already exists", { status: 409 });
  }
}
