import type { Database } from "bun:sqlite";

/** Only account deletion can erase personal history. Shared file operations keep their history, not the actor. */
export function migrateAccountDeletion(database: Database): void {
  if (database.query("SELECT 1 FROM sqlite_master WHERE type = 'trigger' AND name = 'erase_account'").get() !== null) {
    return;
  }
  database.transaction(() => {
    database.run("DROP TRIGGER IF EXISTS playback_audit_log_no_delete");
    database.run(`CREATE TRIGGER playback_audit_log_no_delete BEFORE DELETE ON playback_audit_log
      WHEN EXISTS (SELECT 1 FROM users WHERE id = OLD.user_id)
      BEGIN SELECT RAISE(ABORT, 'playback audit entries are immutable'); END`);
    database.run("DROP TRIGGER IF EXISTS library_activity_log_no_update");
    database.run(`CREATE TRIGGER library_activity_log_no_update BEFORE UPDATE ON library_activity_log
      WHEN EXISTS (SELECT 1 FROM users WHERE id = OLD.actor_user_id)
        OR NEW.actor_user_id != 0 OR NEW.actor_username != 'Deleted user'
        OR NEW.id != OLD.id OR NEW.action != OLD.action OR NEW.subject != OLD.subject
        OR NEW.previous_state IS NOT OLD.previous_state OR NEW.next_state != OLD.next_state
        OR NEW.created_at != OLD.created_at
      BEGIN SELECT RAISE(ABORT, 'library activity entries are immutable'); END`);
    database.run(`CREATE TRIGGER IF NOT EXISTS erase_account AFTER DELETE ON users BEGIN
      DELETE FROM playback_audit_log WHERE user_id = OLD.id;
      UPDATE library_activity_log SET actor_user_id = 0, actor_username = 'Deleted user' WHERE actor_user_id = OLD.id;
      UPDATE library_file_operations SET actor_user_id = 0, actor_username = 'Deleted user' WHERE actor_user_id = OLD.id;
    END`);
  })();
}
