package dev.vpay.tauri.checkout

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import java.net.HttpURLConnection
import java.net.URL

/**
 * Loads the payment-method icons vpay serves. No image library: a handful of
 * small PNGs, fetched once and held in memory for the life of the process.
 *
 * Bounded on every side (https only unless the demo opt-in is set, no
 * redirects, a size ceiling, short timeouts) and silent: a failure is a
 * placeholder on screen, never a log line or an error to the payer. It sends
 * no cookie and no credential; the URL is public by design.
 */
internal object IconLoader {
  private const val MAX_BYTES = 256 * 1024
  private const val TIMEOUT_MS = 8_000

  private val cache = object : LruCache<String, Bitmap>(1024) {
    // Sized in KiB, so the cap is one megabyte of icons.
    override fun sizeOf(key: String, value: Bitmap): Int = value.byteCount / 1024
  }

  fun cached(url: String?): Bitmap? = url?.let { cache.get(it) }

  /** Blocking: call from a background dispatcher. `null` when it cannot be had. */
  fun load(url: String, allowInsecure: Boolean): Bitmap? {
    cache.get(url)?.let { return it }
    val parsed =
      try {
        URL(url)
      } catch (_: Exception) {
        return null
      }
    val secure = parsed.protocol == "https"
    if (!secure && !(allowInsecure && parsed.protocol == "http")) return null
    var connection: HttpURLConnection? = null
    return try {
      connection = (parsed.openConnection() as HttpURLConnection).apply {
        connectTimeout = TIMEOUT_MS
        readTimeout = TIMEOUT_MS
        instanceFollowRedirects = false
        useCaches = true
        setRequestProperty("Accept", "image/png")
      }
      if (connection.responseCode != 200) return null
      val bytes = connection.inputStream.use { stream ->
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(8 * 1024)
        while (true) {
          val read = stream.read(buffer)
          if (read < 0) break
          out.write(buffer, 0, read)
          if (out.size() > MAX_BYTES) return null
        }
        out.toByteArray()
      }
      BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.also { cache.put(url, it) }
    } catch (_: Exception) {
      null
    } finally {
      connection?.disconnect()
    }
  }
}
