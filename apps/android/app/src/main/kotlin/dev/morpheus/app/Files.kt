package dev.morpheus.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.morpheus_ffi.MediaHandle

/** What the open room does with a file that was picked (the e2e bridge calls it too, as a stand-in for the system picker). */
object RoomHooks {
    @Volatile
    var attach: ((name: String, mime: String, bytes: ByteArray) -> Unit)? = null

    /** What the open page does with a picture that was picked (the e2e bridge calls it too). */
    @Volatile
    var picture: ((name: String, bytes: ByteArray) -> Unit)? = null
}

/** A picked file: its name, type and bytes. */
class Picked(val name: String, val mime: String, val bytes: ByteArray)

suspend fun Context.read(uri: Uri): Picked? = withContext(Dispatchers.IO) {
    try {
        var name = "file"
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) name = it.getString(0) ?: name
        }
        val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return@withContext null
        Picked(name, contentResolver.getType(uri) ?: "application/octet-stream", bytes)
    } catch (_: Exception) {
        null
    }
}

/** Fetch a file and hand it to whatever app opens it; the message when that fails. */
suspend fun Context.open(media: MediaHandle, name: String): String? = withContext(Dispatchers.IO) {
    val bytes = media.file() ?: return@withContext dev.morpheus.app.ui.t("Could not download %{name}", "name" to name)
    val dir = File(cacheDir, "opened").apply { mkdirs() }
    val file = File(dir, name.substringAfterLast('/').ifBlank { "file" })
    file.writeBytes(bytes)
    val uri = FileProvider.getUriForFile(this@open, "$packageName.files", file)
    val mime = contentResolver.getType(uri) ?: android.webkit.MimeTypeMap.getSingleton()
        .getMimeTypeFromExtension(file.extension.lowercase()) ?: "*/*"
    val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
        startActivity(Intent.createChooser(intent, name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        null
    } catch (_: Exception) {
        dev.morpheus.app.ui.t("No app can open %{name}", "name" to name)
    }
}

/** Download/save media file to device gallery or downloads folder. */
suspend fun Context.downloadMedia(media: MediaHandle, name: String): String? = withContext(Dispatchers.IO) {
    val bytes = media.file() ?: return@withContext dev.morpheus.app.ui.t("Could not download %{name}", "name" to name)
    val filename = name.substringAfterLast('/').ifBlank { "image.png" }
    try {
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
            val contentValues = android.content.ContentValues().apply {
                put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, filename)
                put(android.provider.MediaStore.MediaColumns.MIME_TYPE, contentResolver.getType(FileProvider.getUriForFile(this@downloadMedia, "$packageName.files", File(cacheDir, filename))) ?: "image/*")
                put(android.provider.MediaStore.MediaColumns.RELATIVE_PATH, android.os.Environment.DIRECTORY_PICTURES + "/Morpheus")
            }
            val uri = contentResolver.insert(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI, contentValues)
                ?: return@withContext dev.morpheus.app.ui.t("Could not save %{name}", "name" to filename)
            contentResolver.openOutputStream(uri)?.use { it.write(bytes) }
                ?: return@withContext dev.morpheus.app.ui.t("Could not save %{name}", "name" to filename)
            dev.morpheus.app.ui.t("Saved to Pictures/Morpheus")
        } else {
            val dir = android.os.Environment.getExternalStoragePublicDirectory(android.os.Environment.DIRECTORY_PICTURES)
            val morpheusDir = File(dir, "Morpheus").apply { mkdirs() }
            val file = File(morpheusDir, filename)
            file.writeBytes(bytes)
            val intent = Intent(Intent.ACTION_MEDIA_SCANNER_SCAN_FILE, Uri.fromFile(file))
            sendBroadcast(intent)
            dev.morpheus.app.ui.t("Saved to %{path}", "path" to file.absolutePath)
        }
    } catch (e: Exception) {
        dev.morpheus.app.ui.t("Download failed: %{err}", "err" to (e.message ?: "unknown error"))
    }
}

fun size(bytes: ULong?): String {
    val n = bytes?.toDouble() ?: return ""
    return when {
        n < 1024 -> "${n.toLong()} B"
        n < 1024 * 1024 -> "%.1f KB".format(n / 1024)
        else -> "%.1f MB".format(n / 1024 / 1024)
    }
}

/** Open a web link in the phone's browser; the message when there is none. */
fun Context.openLink(url: String): String? {
    val address = if (url.startsWith("www.", ignoreCase = true)) "https://$url" else url
    AppState.lastLink = address
    if (AppState.matrixLinks?.invoke(address) == true) return null
    return try {
        startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(address)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        null
    } catch (_: Exception) {
        dev.morpheus.app.ui.t("No app can open %{name}", "name" to address)
    }
}

const val OBTAINX_RELEASE_URL = "https://github.com/bikram-agarwal/ObtainX/releases/latest"

enum class UpdateManager(val appName: String) {
    ObtainX("ObtainX"),
    Obtainium("Obtainium")
}

/** Check which update manager is installed, if any (prefers ObtainX, falls back to Obtainium). */
fun Context.installedUpdateManager(): UpdateManager? {
    if (packageManager.getLaunchIntentForPackage("dev.bikram.obtainx") != null ||
        Intent(Intent.ACTION_VIEW, android.net.Uri.parse("obtainx://app/$packageName")).resolveActivity(packageManager) != null) {
        return UpdateManager.ObtainX
    }
    if (packageManager.getLaunchIntentForPackage("dev.imranr.obtainium") != null ||
        Intent(Intent.ACTION_VIEW, android.net.Uri.parse("obtainium://app/$packageName")).resolveActivity(packageManager) != null) {
        return UpdateManager.Obtainium
    }
    return null
}

/**
 * Open an update:
 * 1. If ObtainX or Obtainium is installed, opens that app directly for Morpheus.
 * 2. If neither is installed, opens ObtainX download page so the user can install ObtainX.
 */
fun Context.openUpdate(releaseUrl: String): String? {
    // 1. Try ObtainX deep link
    val obtainxUri = android.net.Uri.parse("obtainx://app/$packageName")
    val uriIntentX = Intent(Intent.ACTION_VIEW, obtainxUri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    if (uriIntentX.resolveActivity(packageManager) != null) {
        return try {
            startActivity(uriIntentX)
            null
        } catch (_: Exception) {
            openLink(releaseUrl)
        }
    }
    // 2. Try launching ObtainX app directly
    val launchIntentX = packageManager.getLaunchIntentForPackage("dev.bikram.obtainx")
    if (launchIntentX != null) {
        return try {
            startActivity(launchIntentX.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            null
        } catch (_: Exception) {
            openLink(releaseUrl)
        }
    }
    // 3. Try Obtainium deep link
    val obtainiumUri = android.net.Uri.parse("obtainium://app/$packageName")
    val uriIntent = Intent(Intent.ACTION_VIEW, obtainiumUri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    if (uriIntent.resolveActivity(packageManager) != null) {
        return try {
            startActivity(uriIntent)
            null
        } catch (_: Exception) {
            openLink(releaseUrl)
        }
    }
    // 4. Try launching Obtainium app directly
    val launchIntent = packageManager.getLaunchIntentForPackage("dev.imranr.obtainium")
    if (launchIntent != null) {
        return try {
            startActivity(launchIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            null
        } catch (_: Exception) {
            openLink(releaseUrl)
        }
    }
    // 5. Fallback: neither is installed, open ObtainX releases page to install ObtainX
    return openLink(OBTAINX_RELEASE_URL)
}

/** Whether ObtainX or Obtainium is installed on the phone. */
fun Context.hasObtainX(): Boolean = installedUpdateManager() != null

/** Put a picture on the clipboard (as a file this app shares), so other apps can paste it. */
fun Context.copyImage(bytes: ByteArray, mime: String): Boolean = try {
    val dir = File(cacheDir, "opened").apply { mkdirs() }
    val extension = android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "png"
    val file = File(dir, "copied.$extension")
    file.writeBytes(bytes)
    val uri = FileProvider.getUriForFile(this, "$packageName.files", file)
    val clipboard = getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
    clipboard.setPrimaryClip(android.content.ClipData.newUri(contentResolver, "image", uri))
    true
} catch (_: Exception) {
    false
}

/** [read] without waiting for a thread: for a grant that is gone once the call that carried it returns (a picture from the keyboard). */
fun Context.readNow(uri: Uri): Picked? = try {
    var name = "file"
    contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) name = it.getString(0) ?: name
    }
    val mime = contentResolver.getType(uri) ?: "application/octet-stream"
    if (!name.contains('.')) name += "." + (android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "bin")
    contentResolver.openInputStream(uri)?.use { Picked(name, mime, it.readBytes()) }
} catch (_: Exception) {
    null
}
