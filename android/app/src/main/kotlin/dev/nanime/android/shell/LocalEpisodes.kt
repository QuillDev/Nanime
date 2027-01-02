package dev.nanime.android.shell

import android.app.DownloadManager
import android.content.Context
import android.content.SharedPreferences
import android.database.Cursor
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.core.content.edit
import androidx.core.net.toUri
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

private const val PARTIAL = ".part"
private const val POLL_MS = 1000L

/** Saves episodes with the system's download manager, which carries on while the app is closed. */
internal class LocalEpisodes(
    private val context: Context,
    private val preferences: SharedPreferences,
    private val tell: (String, Any) -> Unit,
) {
    private val manager = context.getSystemService(DownloadManager::class.java)
    private val folder = context.getExternalFilesDir("episodes")
    private val main = Handler(Looper.getMainLooper())
    private val sizes = mutableMapOf<String, Long>()
    private val poll = Runnable(::check)

    /** A copy keeps the partial name until all of it is here. */
    private fun whole(key: String) = File(folder, key)
    private fun partial(key: String) = File(folder, "$key$PARTIAL")
    private fun job(key: String): Long = preferences.getLong("local:$key", -1)

    fun recall(user: Long) {
        val files = JSONArray()
        folder?.listFiles()?.forEach { files.put(news(it.name.removeSuffix(PARTIAL), it.length(), !it.name.endsWith(PARTIAL))) }
        tell(
            "locals",
            JSONObject().put("user", user).put("able", folder != null && manager != null)
                .put("items", preferences.getString("locals:$user", null) ?: JSONObject.NULL).put("files", files),
        )
    }

    fun keep(user: Long, items: String?) = preferences.edit { putString("locals:$user", items) }

    fun fetch(server: Session, key: String, path: String, size: Long, title: String) {
        if (whole(key).exists()) {
            tell("local", news(key, size, true))
            return
        }
        if (job(key) < 0) {
            val url = server.base.resolve(path) ?: return
            partial(key).delete()
            val request = DownloadManager.Request(url.toString().toUri())
                .setTitle(title)
                .setDestinationInExternalFilesDir(context, "episodes", "$key$PARTIAL")
                .addRequestHeader("User-Agent", server.agent)
            server.cookieHeader()?.let { request.addRequestHeader("Cookie", it) }
            val id = manager.enqueue(request)
            preferences.edit { putLong("local:$key", id) }
        }
        sizes[key] = size
        main.removeCallbacks(poll)
        main.post(poll)
    }

    fun drop(key: String) {
        sizes.remove(key)
        // Forgetting a download deletes its file too.
        if (job(key) >= 0) manager.remove(job(key))
        forget(key)
        partial(key).delete()
        whole(key).delete()
    }

    fun address(key: String): Uri = Uri.fromFile(whole(key))

    fun close() = main.removeCallbacks(poll)

    private fun forget(key: String) = preferences.edit { remove("local:$key") }

    private fun news(key: String, got: Long, done: Boolean, error: String = "") =
        JSONObject().put("key", key).put("got", got).put("done", done).put("error", error)

    private fun check() {
        for ((key, size) in sizes.toMap()) {
            val report = manager.query(DownloadManager.Query().setFilterById(job(key))).use { row ->
                if (row.moveToFirst()) read(row, key, size) else stopped(key, "failed")
            }
            tell("local", report)
        }
        if (sizes.isNotEmpty()) main.postDelayed(poll, POLL_MS)
    }

    private fun read(row: Cursor, key: String, size: Long): JSONObject {
        fun number(column: String) = row.getLong(row.getColumnIndexOrThrow(column))
        val got = maxOf(0, number(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR))
        return when (number(DownloadManager.COLUMN_STATUS).toInt()) {
            DownloadManager.STATUS_SUCCESSFUL -> {
                // Renamed before it is forgotten, since that deletes the file it knows.
                if (partial(key).length() != size || !partial(key).renameTo(whole(key))) return stopped(key, "failed")
                manager.remove(job(key))
                sizes.remove(key)
                forget(key)
                news(key, size, true)
            }
            DownloadManager.STATUS_FAILED -> stopped(
                key,
                when (number(DownloadManager.COLUMN_REASON).toInt()) {
                    DownloadManager.ERROR_INSUFFICIENT_SPACE -> "space"
                    DownloadManager.ERROR_HTTP_DATA_ERROR, DownloadManager.ERROR_CANNOT_RESUME, in 500..599 -> "network"
                    else -> "failed"
                },
            )
            else -> news(key, got, false)
        }
    }

    private fun stopped(key: String, error: String): JSONObject {
        drop(key)
        return news(key, 0, false, error)
    }
}
