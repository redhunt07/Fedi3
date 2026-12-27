package org.fedi3.client

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.concurrent.thread

/**
 * The key that encrypts the account's private key and the background copy of
 * the configuration. It is a random value stored in the app's private files,
 * wrapped by a key that never leaves the Android Keystore, so a copy of the
 * app's files alone cannot open the account.
 *
 * Both Flutter engines (the interface and the keep-alive service) ask for it
 * through their own channel; they share this object and its lock, so the key
 * is created exactly once. The Dart side is `app/lib/state/device_key.dart`.
 */
object DeviceKey {
    private const val ALIAS = "fedi3_device_key_v1"
    private const val FILE = "device_key.bin"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"
    private const val IV_BYTES = 12

    /** The key exists but the Keystore did not open it. Never answered with a new key. */
    class Locked(message: String, cause: Throwable) : Exception(message, cause)

    /**
     * Returns the key, creating it at the first call. Null when this phone
     * could not create one: nothing is encrypted and keys stay as they were.
     */
    @Synchronized
    fun obtain(context: Context): ByteArray? {
        val file = File(context.noBackupFilesDir, FILE)
        if (file.exists()) {
            try {
                return unwrap(file.readBytes())
            } catch (e: Exception) {
                throw Locked("Android Keystore did not open the device key: $e", e)
            }
        }
        return try {
            val key = ByteArray(32).also { SecureRandom().nextBytes(it) }
            val tmp = File(file.path + ".tmp")
            tmp.writeBytes(wrap(key))
            check(unwrap(tmp.readBytes()).contentEquals(key)) { "verification failed" }
            check(tmp.renameTo(file)) { "rename failed" }
            key
        } catch (e: Exception) {
            null
        }
    }

    private fun keystore() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun wrap(plain: ByteArray): ByteArray {
        val key = keystore().getKey(ALIAS, null) as SecretKey? ?: KeyGenerator
            .getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
            .apply {
                init(
                    KeyGenParameterSpec.Builder(
                        ALIAS,
                        KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                    )
                        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                        .setKeySize(256)
                        .build()
                )
            }
            .generateKey()
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        return cipher.iv + cipher.doFinal(plain)
    }

    private fun unwrap(wrapped: ByteArray): ByteArray {
        require(wrapped.size > IV_BYTES) { "device key file is damaged" }
        val key = keystore().getKey(ALIAS, null) as SecretKey?
            ?: error("the Keystore entry is missing")
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, wrapped, 0, IV_BYTES))
        return cipher.doFinal(wrapped, IV_BYTES, wrapped.size - IV_BYTES)
    }

    /** Answers `obtain` on the engine behind [messenger]. */
    fun listen(context: Context, messenger: BinaryMessenger) {
        val app = context.applicationContext
        val main = Handler(Looper.getMainLooper())
        MethodChannel(messenger, "org.fedi3.client/device_key")
            .setMethodCallHandler { call, result ->
                if (call.method != "obtain") return@setMethodCallHandler result.notImplemented()
                thread(name = "device-key") {
                    val answer = runCatching { obtain(app) }
                    main.post {
                        answer.fold(
                            { result.success(it) },
                            { result.error("locked", it.message, null) },
                        )
                    }
                }
            }
    }
}
