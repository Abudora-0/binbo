package app.binbo.android

import android.app.Activity
import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.security.KeyStore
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
class WriteArgs {
  lateinit var key: String
  lateinit var value: String
}

/** Keeps secrets sealed with a key that never leaves the Android Keystore. */
@TauriPlugin
class SecretsPlugin(private val activity: Activity) : Plugin(activity) {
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
