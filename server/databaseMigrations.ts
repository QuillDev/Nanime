import { migrateAccountDeletion } from "./accountMigration.ts";
import type { Database } from "bun:sqlite";
import { createHash } from "node:crypto";
import { TableColumnRowSchema, UserRowSchema, type TableColumnRow } from "./databaseRows.ts";

const AdminSetupRowSchema = UserRowSchema.pick({ password_hash: true, setup_token_hash: true });

function tableColumns(database: Database, table: string): readonly TableColumnRow[] {
  return TableColumnRowSchema.array().parse(database.query(`PRAGMA table_info(${table})`).all());
}

function migrateUsers(database: Database, adminSetupToken: string): void {
  database.run(`
    CREATE TABLE IF NOT EXISTS users (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      username TEXT NOT NULL UNIQUE COLLATE NOCASE,
      password_hash TEXT,
      setup_token_hash TEXT,
      is_admin INTEGER NOT NULL DEFAULT 0,
      created_at INTEGER NOT NULL
    )
  `);
  const userColumns = tableColumns(database, "users");
  if (!userColumns.some((column) => column.name === "setup_token_hash")) {
    database.run("ALTER TABLE users ADD COLUMN setup_token_hash TEXT");
  }
  if (!userColumns.some((column) => column.name === "preferred_audio_language")) {
    database.run("ALTER TABLE users ADD COLUMN preferred_audio_language TEXT");
  }
  if (!userColumns.some((column) => column.name === "deactivated")) {
    database.run("ALTER TABLE users ADD COLUMN deactivated INTEGER NOT NULL DEFAULT 0");
  }
  if (!userColumns.some((column) => column.name === "reset_expires_at")) {
    database.run("ALTER TABLE users ADD COLUMN reset_expires_at INTEGER");
  }
  if (adminSetupToken !== "" && adminSetupToken.length < 32) {
    throw new Error("NANIME_ADMIN_SETUP_TOKEN must contain at least 32 characters");
  }
  const adminState = AdminSetupRowSchema.nullable().parse(database.query(`
    SELECT password_hash, setup_token_hash FROM users WHERE username = ?
  `).get("admin"));
  if (
    adminSetupToken === "" &&
    (adminState === null || adminState.password_hash === null && adminState.setup_token_hash === null)
  ) {
    throw new Error("NANIME_ADMIN_SETUP_TOKEN is required for initial setup");
  }
  const adminTokenHash = adminSetupToken === ""
    ? null
    : createHash("sha256").update(adminSetupToken).digest("hex");
  database.query<void, [string, string | null, number]>(`
    INSERT INTO users (username, setup_token_hash, is_admin, created_at)
    VALUES (?, ?, 1, ?)
    ON CONFLICT(username) DO UPDATE SET is_admin = 1
  `).run("admin", adminTokenHash, Date.now());
  if (adminTokenHash !== null) {
    database.query<void, [string, string]>(`
      UPDATE users SET setup_token_hash = ?
      WHERE username = ? AND password_hash IS NULL AND setup_token_hash IS NULL
    `).run(adminTokenHash, "admin");
  }
  database.run(`
    CREATE TABLE IF NOT EXISTS sessions (
      token_hash TEXT PRIMARY KEY,
      user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
      expires_at INTEGER NOT NULL,
      created_at INTEGER NOT NULL
    )
  `);
  database.run("CREATE INDEX IF NOT EXISTS sessions_user_id ON sessions(user_id)");
  database.run("CREATE INDEX IF NOT EXISTS sessions_expires_at ON sessions(expires_at)");
  // Pending TV sign-ins (server/deviceLogins.ts); a row lives at most ten minutes.
  database.run(`
    CREATE TABLE IF NOT EXISTS device_logins (
      device_hash TEXT PRIMARY KEY,
      user_code TEXT NOT NULL UNIQUE,
      device TEXT NOT NULL,
      user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
      created_at INTEGER NOT NULL,
      expires_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS agent_keys (
      id INTEGER PRIMARY KEY,
      name TEXT NOT NULL,
      key_hash TEXT NOT NULL UNIQUE,
      user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
      created_at INTEGER NOT NULL,
      last_used_at INTEGER
    )
  `);
}

function migratePlayback(database: Database): void {
  const playbackColumns = tableColumns(database, "playback_progress");
  const hasLegacyProgress = playbackColumns.length > 0 &&
    !playbackColumns.some((column) => column.name === "user_id");
  const moveLegacyProgress = database.transaction(() => {
    database.run("ALTER TABLE playback_progress RENAME TO playback_progress_legacy");
    database.run(`
      CREATE TABLE playback_progress (
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        rel TEXT NOT NULL,
        position REAL NOT NULL,
        duration REAL NOT NULL,
        completed INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        dismissed_at INTEGER,
        PRIMARY KEY (user_id, rel)
      )
    `);
    database.run(`
      INSERT INTO playback_progress (user_id, rel, position, duration, completed, updated_at)
      SELECT users.id, legacy.rel, legacy.position, legacy.duration, legacy.completed, legacy.updated_at
      FROM playback_progress_legacy AS legacy
      CROSS JOIN users
      WHERE users.username = 'admin'
    `);
    database.run("DROP TABLE playback_progress_legacy");
  });
  if (hasLegacyProgress) {
    moveLegacyProgress();
  }
  database.run(`
    CREATE TABLE IF NOT EXISTS playback_progress (
      user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
      rel TEXT NOT NULL,
      position REAL NOT NULL,
      duration REAL NOT NULL,
      completed INTEGER NOT NULL,
      updated_at INTEGER NOT NULL,
      dismissed_at INTEGER,
      PRIMARY KEY (user_id, rel)
    )
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS playback_audit_log (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      user_id INTEGER NOT NULL,
      actor_user_id INTEGER,
      actor_username TEXT NOT NULL,
      rel TEXT NOT NULL,
      action TEXT NOT NULL,
      origin TEXT NOT NULL,
      previous_state TEXT,
      next_state TEXT,
      anilist_media_id INTEGER,
      episode INTEGER,
      total_episodes INTEGER,
      session_seconds REAL,
      reverts_event_id INTEGER,
      created_at INTEGER NOT NULL
    )
  `);
  const playbackAuditColumns = tableColumns(database, "playback_audit_log");
  if (!playbackAuditColumns.some((column) => column.name === "session_seconds")) {
    database.run("ALTER TABLE playback_audit_log ADD COLUMN session_seconds REAL");
  }
  database.run(`
    CREATE INDEX IF NOT EXISTS playback_audit_user_created
    ON playback_audit_log(user_id, created_at DESC, id DESC)
  `);
  database.run(`
    CREATE INDEX IF NOT EXISTS playback_audit_user_rel_created
    ON playback_audit_log(user_id, rel, created_at DESC, id DESC)
  `);
  database.run(`
    CREATE TRIGGER IF NOT EXISTS playback_audit_log_no_update
    BEFORE UPDATE ON playback_audit_log
    BEGIN
      SELECT RAISE(ABORT, 'playback audit entries are immutable');
    END
  `);
  database.run(`CREATE TABLE IF NOT EXISTS playback_event_receipts (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, event_id TEXT NOT NULL,
    response TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY (user_id, event_id)
  )`);
  database.run(`
    CREATE TABLE IF NOT EXISTS library_activity_log (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      actor_user_id INTEGER NOT NULL,
      actor_username TEXT NOT NULL,
      action TEXT NOT NULL,
      subject TEXT NOT NULL,
      previous_state TEXT,
      next_state TEXT NOT NULL,
      created_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE INDEX IF NOT EXISTS library_activity_created
    ON library_activity_log(created_at DESC, id DESC)
  `);
  database.run(`
    CREATE TRIGGER IF NOT EXISTS library_activity_log_no_delete
    BEFORE DELETE ON library_activity_log
    BEGIN
      SELECT RAISE(ABORT, 'library activity entries are immutable');
    END
  `);
  const currentPlaybackColumns = tableColumns(database, "playback_progress");
  if (!currentPlaybackColumns.some((column) => column.name === "dismissed_at")) {
    database.run("ALTER TABLE playback_progress ADD COLUMN dismissed_at INTEGER");
  }
  database.run(`CREATE TABLE IF NOT EXISTS user_show_preferences (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, show TEXT NOT NULL, audio_language TEXT, audio_label TEXT,
    subtitle_mode TEXT, subtitle_language TEXT, subtitle_label TEXT, updated_at INTEGER NOT NULL, PRIMARY KEY (user_id, show)
  )`);
}

function migrateLibraryCaches(database: Database): void {
  database.run(`
    CREATE TABLE IF NOT EXISTS media_metadata (
      key TEXT PRIMARY KEY,
      payload TEXT NOT NULL,
      updated_at INTEGER NOT NULL
    )
  `);
  // Matches now live in each folder's nanime.json. media_metadata is the legacy
  // key-addressed store, read once to write those files and otherwise left as is;
  // metadata_cache holds the fetched provider payload for each distinct match.
  database.run(`
    CREATE TABLE IF NOT EXISTS metadata_cache (
      ref TEXT PRIMARY KEY,
      payload TEXT NOT NULL,
      updated_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS episode_metadata_cache (
      anilist_id INTEGER PRIMARY KEY,
      providers TEXT NOT NULL,
      payload TEXT NOT NULL,
      updated_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS metadata_files_migration (
      id INTEGER PRIMARY KEY CHECK (id = 1),
      migrated_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS media_library (
      rel TEXT PRIMARY KEY,
      name TEXT NOT NULL,
      folder TEXT NOT NULL,
      size INTEGER NOT NULL,
      direct INTEGER NOT NULL,
      added_at INTEGER NOT NULL DEFAULT 0
    )
  `);
  if (!tableColumns(database, "media_library").some((column) => column.name === "added_at")) {
    database.run("ALTER TABLE media_library ADD COLUMN added_at INTEGER NOT NULL DEFAULT 0");
  }
  database.run(`
    CREATE TABLE IF NOT EXISTS media_library_state (
      id INTEGER PRIMARY KEY CHECK (id = 1),
      last_scanned_at INTEGER NOT NULL,
      entry_count INTEGER NOT NULL
    )
  `);
}

function migrateJobsAndAniList(database: Database): void {
  database.run(`
    CREATE TABLE IF NOT EXISTS transcode_jobs (
      id TEXT PRIMARY KEY,
      source_rel TEXT NOT NULL,
      preset TEXT NOT NULL,
      output_rel TEXT NOT NULL,
      status TEXT NOT NULL,
      input_size INTEGER NOT NULL,
      output_size INTEGER,
      progress REAL NOT NULL DEFAULT 0,
      speed REAL NOT NULL DEFAULT 0,
      started_at INTEGER,
      error TEXT,
      original_deleted INTEGER NOT NULL DEFAULT 0,
      created_at INTEGER NOT NULL,
      updated_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE INDEX IF NOT EXISTS transcode_jobs_source_created
    ON transcode_jobs(source_rel, created_at DESC)
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS offline_media_artifacts (
      id TEXT PRIMARY KEY,
      source_rel TEXT NOT NULL,
      source_size INTEGER NOT NULL,
      source_modified_at REAL NOT NULL,
      audio_index INTEGER NOT NULL,
      direct INTEGER NOT NULL,
      output_name TEXT,
      status TEXT NOT NULL,
      progress REAL NOT NULL DEFAULT 0,
      speed REAL NOT NULL DEFAULT 0,
      duration REAL NOT NULL DEFAULT 0,
      size_bytes INTEGER,
      mime_type TEXT NOT NULL,
      error TEXT,
      created_at INTEGER NOT NULL,
      updated_at INTEGER NOT NULL,
      UNIQUE(source_rel, source_size, source_modified_at, audio_index)
    )
  `);
  database.run(`
    CREATE INDEX IF NOT EXISTS offline_media_artifacts_status_created
    ON offline_media_artifacts(status, created_at)
  `);
  database.run(`
    UPDATE offline_media_artifacts
    SET status = 'queued', progress = 0, speed = 0, error = NULL
    WHERE status = 'preparing'
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS media_scans (
      source_rel TEXT PRIMARY KEY,
      status TEXT NOT NULL,
      file_size INTEGER NOT NULL,
      modified_at INTEGER NOT NULL,
      duration REAL,
      format_name TEXT,
      video_codec TEXT,
      width INTEGER,
      height INTEGER,
      audio_bytes INTEGER NOT NULL DEFAULT 0,
      subtitle_bytes INTEGER NOT NULL DEFAULT 0,
      scanned_at INTEGER,
      error TEXT,
      created_at INTEGER NOT NULL,
      updated_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS media_scan_tracks (
      source_rel TEXT NOT NULL REFERENCES media_scans(source_rel) ON DELETE CASCADE,
      stream_index INTEGER NOT NULL,
      kind TEXT NOT NULL,
      size_bytes INTEGER NOT NULL,
      PRIMARY KEY (source_rel, stream_index, kind)
    )
  `);
  database.run("CREATE INDEX IF NOT EXISTS media_scans_status_created ON media_scans(status, created_at)");
  const transcodeColumns = tableColumns(database, "transcode_jobs");
  if (!transcodeColumns.some((column) => column.name === "progress")) {
    database.run("ALTER TABLE transcode_jobs ADD COLUMN progress REAL NOT NULL DEFAULT 0");
  }
  if (!transcodeColumns.some((column) => column.name === "speed")) {
    database.run("ALTER TABLE transcode_jobs ADD COLUMN speed REAL NOT NULL DEFAULT 0");
  }
  if (!transcodeColumns.some((column) => column.name === "started_at")) {
    database.run("ALTER TABLE transcode_jobs ADD COLUMN started_at INTEGER");
  }
  database.run(`
    CREATE TABLE IF NOT EXISTS anilist_accounts (
      user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
      anilist_id INTEGER NOT NULL UNIQUE,
      anilist_name TEXT NOT NULL,
      avatar_url TEXT,
      encrypted_token TEXT NOT NULL,
      token_expires_at INTEGER NOT NULL,
      created_at INTEGER NOT NULL,
      updated_at INTEGER NOT NULL
    )
  `);
  database.run(`
    CREATE TABLE IF NOT EXISTS anilist_oauth_states (
      state_hash TEXT PRIMARY KEY,
      user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
      expires_at INTEGER NOT NULL,
      created_at INTEGER NOT NULL
    )
  `);
  database.run("CREATE INDEX IF NOT EXISTS anilist_oauth_states_expires_at ON anilist_oauth_states(expires_at)");
  database.run(`
    CREATE TABLE IF NOT EXISTS anilist_sync_progress (
      user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
      media_id INTEGER NOT NULL,
      progress INTEGER NOT NULL,
      status TEXT NOT NULL,
      updated_at INTEGER NOT NULL,
      PRIMARY KEY (user_id, media_id)
    )
  `);
}

function migrateWatchParties(database: Database): void {
  database.run(`
    CREATE TABLE IF NOT EXISTS watch_together (
      id TEXT PRIMARY KEY,
      host_id INTEGER NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
      host_token TEXT NOT NULL,
      rel TEXT NOT NULL,
      position REAL NOT NULL,
      paused INTEGER NOT NULL,
      rate REAL NOT NULL,
      updated_at INTEGER NOT NULL
    )
  `);
  const partyColumns = tableColumns(database, "watch_together");
  if (!partyColumns.some((column) => column.name === "host_member_id")) {
    database.transaction(() => {
      database.run(`CREATE TABLE watch_together_membership_migration (
        id TEXT PRIMARY KEY,
        host_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        host_token TEXT NOT NULL, rel TEXT NOT NULL, position REAL NOT NULL,
        paused INTEGER NOT NULL, rate REAL NOT NULL, updated_at INTEGER NOT NULL,
        host_member_id TEXT, generation INTEGER NOT NULL DEFAULT 1,
        active_at INTEGER NOT NULL
      )`);
      database.run(`INSERT INTO watch_together_membership_migration
        (id, host_id, host_token, rel, position, paused, rate, updated_at, active_at)
        SELECT id, host_id, host_token, rel, position, paused, rate, updated_at, updated_at FROM watch_together`);
      database.run("DROP TABLE watch_together");
      database.run("ALTER TABLE watch_together_membership_migration RENAME TO watch_together");
    })();
  }
  database.run(`CREATE TABLE IF NOT EXISTS watch_together_members (
    id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL REFERENCES watch_together(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL,
    connection_id TEXT NOT NULL,
    incarnation INTEGER NOT NULL,
    joined_at INTEGER NOT NULL,
    seen_at INTEGER NOT NULL,
    left_at INTEGER,
    UNIQUE (room_id, token_hash)
  )`);
  database.run("CREATE INDEX IF NOT EXISTS watch_members_room ON watch_together_members(room_id, seen_at)");
}

function migrateFileOperations(database: Database): void {
  database.run(`CREATE TABLE IF NOT EXISTS library_file_operations (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    status TEXT NOT NULL,
    actor_user_id INTEGER NOT NULL,
    actor_username TEXT NOT NULL,
    steps TEXT NOT NULL,
    reverts_operation_id TEXT,
    reverted_by_operation_id TEXT,
    error TEXT,
    progress TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
  )`);
  // Per-step checkpoints: which steps started, and the identity of anything a
  // step created, so recovery only ever removes or moves what it can prove.
  const fileOperationColumns = tableColumns(database, "library_file_operations");
  if (!fileOperationColumns.some((column) => column.name === "progress")) {
    database.run("ALTER TABLE library_file_operations ADD COLUMN progress TEXT");
  }
  database.run("CREATE INDEX IF NOT EXISTS library_file_operations_status ON library_file_operations(status, created_at)");
  database.run(`CREATE TABLE IF NOT EXISTS media_path_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id TEXT NOT NULL,
    old_rel TEXT NOT NULL,
    new_rel TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    audit_watermark INTEGER
  )`);
  // The newest playback audit id when the move committed: audit entries at or
  // below it were recorded before the move, so path history never relies on
  // timestamps that can tie.
  const pathHistoryColumns = tableColumns(database, "media_path_history");
  if (!pathHistoryColumns.some((column) => column.name === "audit_watermark")) {
    database.run("ALTER TABLE media_path_history ADD COLUMN audit_watermark INTEGER");
  }
  database.run("CREATE INDEX IF NOT EXISTS media_path_history_old ON media_path_history(old_rel, id)");
  database.run("CREATE INDEX IF NOT EXISTS media_path_history_new ON media_path_history(new_rel, id)");
  database.run(`CREATE TRIGGER IF NOT EXISTS media_path_history_no_update
    BEFORE UPDATE ON media_path_history
    BEGIN
      SELECT RAISE(ABORT, 'media path history entries are immutable');
    END`);
  database.run(`CREATE TRIGGER IF NOT EXISTS media_path_history_no_delete
    BEFORE DELETE ON media_path_history
    BEGIN
      SELECT RAISE(ABORT, 'media path history entries are immutable');
    END`);
}

/** Creates every table and upgrades older Nanime files in place, oldest change first. */
export function migrateDatabase(database: Database, adminSetupToken: string): void {
  migrateUsers(database, adminSetupToken);
  migratePlayback(database);
  migrateLibraryCaches(database);
  migrateJobsAndAniList(database);
  migrateWatchParties(database);
  migrateFileOperations(database);
  migrateAccountDeletion(database);
}
