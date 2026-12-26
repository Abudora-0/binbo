package app.binbo.android

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.webkit.MimeTypeMap
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import java.io.File
import java.security.KeyStore
import java.util.UUID
import kotlin.concurrent.thread
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

private const val KEYSTORE = "AndroidKeyStore"
private const val ALIAS = "binbo-secrets"
private const val TRANSFORMATION = "AES/GCM/NoPadding"
private const val IV_BYTES = 12
private const val TAG_BITS = 128

@InvokeArg
class ReadArgs {
  lateinit var key: String
}

@InvokeArg
class PickArgs {
  lateinit var folder: String
}

@InvokeArg
class PathArgs {
  lateinit var path: String
}

@InvokeArg
class LinkArgs {
  lateinit var url: String
}

@InvokeArg
class BusyArgs {
  var on = false
}

@InvokeArg
class WriteArgs {
  lateinit var key: String
  lateinit var value: String
}

/**
 * The parts only Java can reach: secrets sealed with a key that never leaves the Android
 * Keystore, Google's QR scanner, and the phone's own files and apps.
 */
@TauriPlugin
class DevicePlugin(private val activity: Activity) : Plugin(activity) {
  private val sealed by lazy { activity.getSharedPreferences("secrets", Context.MODE_PRIVATE) }

  @Command
  fun read(invoke: Invoke) {
    val args = invoke.parseArgs(ReadArgs::class.java)
    val result = JSObject()
    sealed.getString(args.key, null)?.let {
      val bytes = Base64.decode(it, Base64.NO_WRAP)
      val cipher = Cipher.getInstance(TRANSFORMATION)
      cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES))
      val plain = cipher.doFinal(bytes, IV_BYTES, bytes.size - IV_BYTES)
      result.put("value", String(plain, Charsets.UTF_8))
    }
    invoke.resolve(result)
  }

  @Command
  fun write(invoke: Invoke) {
    val args = invoke.parseArgs(WriteArgs::class.java)
    val cipher = Cipher.getInstance(TRANSFORMATION)
    cipher.init(Cipher.ENCRYPT_MODE, key())
    val bytes = cipher.iv + cipher.doFinal(args.value.toByteArray(Charsets.UTF_8))
    // Written before returning, as a file may be locked with it straight away.
    val saved = sealed.edit().putString(args.key, Base64.encodeToString(bytes, Base64.NO_WRAP)).commit()
    if (saved) invoke.resolve() else invoke.reject("could not save the secret")
  }

  @Command
  fun scan(invoke: Invoke) {
    val options = GmsBarcodeScannerOptions.Builder()
      .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
      .enableAutoZoom()
      .build()
    GmsBarcodeScanning.getClient(activity, options)
      .startScan()
      .addOnSuccessListener { invoke.resolve(JSObject().apply { put("value", it.rawValue) }) }
      .addOnCanceledListener { invoke.resolve(JSObject()) }
      .addOnFailureListener {
        invoke.reject("The scanner is not ready. Check your connection and try again in a minute.")
      }
  }

  /** Lets the user choose files and copies them in, as rclone cannot open content addresses. */
  @Command
  fun pick(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType("*/*")
      .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
    startActivityForResult(invoke, intent, "picked")
  }

  @ActivityCallback
  fun picked(invoke: Invoke, result: ActivityResult) {
    val folder = File(invoke.parseArgs(PickArgs::class.java).folder)
    val data = result.data
    val chosen = data?.clipData?.let { clip -> (0 until clip.itemCount).map { clip.getItemAt(it).uri } }
      ?: listOfNotNull(data?.data)
    thread {
      try {
        val paths = chosen.map { copy(it, File(folder, UUID.randomUUID().toString())).path }
        invoke.resolve(JSObject().apply { put("paths", JSArray(paths)) })
      } catch (error: Exception) {
        folder.deleteRecursively()
        invoke.reject("That file could not be read. Check that the phone has room for a copy.")
      }
    }
  }

  private fun copy(source: Uri, into: File): File {
    val resolver = activity.contentResolver
    val named = resolver.query(source, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
      if (it.moveToFirst()) it.getString(0) else null
    }
    val name = named?.replace('/', '_')?.takeUnless { it.isBlank() || it == "." || it == ".." } ?: "file"
    into.mkdirs()
    val file = File(into, name)
    resolver.openInputStream(source)!!.use { from -> file.outputStream().use { from.copyTo(it) } }
    return file
  }

  /** Moves a downloaded file into Downloads/Binbo, where other apps can find it. */
  @Command
  fun save(invoke: Invoke) {
    val file = File(invoke.parseArgs(PathArgs::class.java).path)
    thread {
      val resolver = activity.contentResolver
      val values = ContentValues().apply {
        put(MediaStore.Downloads.DISPLAY_NAME, file.name)
        put(MediaStore.Downloads.MIME_TYPE, typeOf(file))
        put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/Binbo")
        put(MediaStore.Downloads.IS_PENDING, 1)
      }
      var saved: Uri? = null
      try {
        val target = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)!!
        saved = target
        resolver.openOutputStream(target)!!.use { to -> file.inputStream().use { it.copyTo(to) } }
        resolver.update(target, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
        file.delete()
        invoke.resolve()
      } catch (error: Exception) {
        saved?.let { resolver.delete(it, null, null) }
        invoke.reject("The file could not be saved to Downloads. Check that the phone has room.")
      }
    }
  }

  @Command
  fun open(invoke: Invoke) {
    val file = File(invoke.parseArgs(PathArgs::class.java).path)
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
    val intent = Intent(Intent.ACTION_VIEW)
      .setDataAndType(uri, typeOf(file))
      .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    start(invoke, intent, "No app on this phone can open this kind of file. Download it instead.")
  }

  @Command
  fun browse(invoke: Invoke) {
    val url = invoke.parseArgs(LinkArgs::class.java).url
    start(invoke, Intent(Intent.ACTION_VIEW, Uri.parse(url)), "No app on this phone can open that link.")
  }

  /** Keeps Android from stopping the app while files are being copied. */
  @Command
  fun busy(invoke: Invoke) {
    val service = Intent(activity, TransferService::class.java)
    if (invoke.parseArgs(BusyArgs::class.java).on) {
      activity.startForegroundService(service)
    } else {
      activity.stopService(service)
    }
    invoke.resolve()
  }

  private fun start(invoke: Invoke, intent: Intent, refusal: String) {
    try {
      activity.startActivity(intent)
      invoke.resolve()
    } catch (error: ActivityNotFoundException) {
      invoke.reject(refusal)
    }
  }

  private fun typeOf(file: File) =
    MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"

  private fun key(): SecretKey {
    val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    (store.getKey(ALIAS, null) as SecretKey?)?.let { return it }
    val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
    val spec = KeyGenParameterSpec.Builder(ALIAS, purposes)
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
      .apply { init(spec) }
      .generateKey()
  }
}
