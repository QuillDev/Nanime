package dev.nanime.android.shell

import okhttp3.HttpUrl
import java.io.File
import java.io.IOException
import java.security.MessageDigest

/** Server replies kept with saved episodes, for when the server can't be reached. */
internal class KeptReplies(private val folder: File) {
    /** One file for an address, however its query was escaped. */
    private fun file(url: HttpUrl): File {
        val query = (0 until url.querySize).map { url.queryParameterName(it) to url.queryParameterValue(it) }
        val name = listOf(url.scheme, url.host, url.port, url.pathSegments, query).joinToString("\n")
        val digest = MessageDigest.getInstance("SHA-256").digest(name.toByteArray())
        return File(folder, digest.joinToString("") { "%02x".format(it) })
    }

    fun has(url: HttpUrl): Boolean = file(url).exists()

    fun read(url: HttpUrl): ByteArray? = try {
        file(url).takeIf(File::exists)?.readBytes()
    } catch (_: IOException) {
        null
    }

    /** Written beside the old reply first, so a full disk never leaves half of one. */
    fun write(url: HttpUrl, data: ByteArray) {
        var fresh: File? = null
        try {
            folder.mkdirs()
            fresh = File.createTempFile("reply", null, folder)
            fresh.writeBytes(data)
            fresh.renameTo(file(url))
        } catch (_: IOException) {
            fresh?.delete()
        }
    }

    fun remove(url: HttpUrl) {
        file(url).delete()
    }
}
