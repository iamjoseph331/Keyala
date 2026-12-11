package io.keyala.android.platform

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import androidx.core.content.edit
import io.keyala.android.BuildConfig
import io.keyala.android.StoredSession
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Session ciphertext stays out of Android backup; origin is authenticated along with the bytes. */
class SessionVault(context: Context) {
    private val directory = File(context.noBackupFilesDir, "sessions").apply { mkdirs() }
    private val preferences = context.getSharedPreferences("keyala_settings", Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true }
    var server: String
        get() = preferences.getString("server", BuildConfig.DEFAULT_SERVER)!!
        set(value) { preferences.edit().putString("server", value).apply() }
    var requireDeviceAuth: Boolean
        get() = preferences.getBoolean("device_auth", false)
        set(value) { preferences.edit().putBoolean("device_auth", value).apply() }
    var showWalletTokens: Boolean
        get() = preferences.getBoolean("wallet_tokens", false)
        set(value) { preferences.edit { putBoolean("wallet_tokens", value) } }

    private fun file(origin: String) = AtomicFile(File(directory,
        MessageDigest.getInstance("SHA-256").digest(origin.toByteArray()).joinToString("") { "%02x".format(it) }))
    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        return store.getKey("keyala.session", null) as? SecretKey ?: KeyGenerator.getInstance(
            KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder("keyala.session", KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setRandomizedEncryptionRequired(true).build())
        }.generateKey()
    }
    @Synchronized fun load(origin: String): StoredSession? = runCatching {
        val bytes = file(origin).readFully()
        require(bytes.size > 28)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes.copyOfRange(0, 12)))
        cipher.updateAAD(origin.toByteArray())
        json.decodeFromString<StoredSession>(cipher.doFinal(bytes.copyOfRange(12, bytes.size)).decodeToString())
    }.getOrNull()

    @Synchronized fun save(origin: String, session: StoredSession) {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(origin.toByteArray())
        val bytes = cipher.iv + cipher.doFinal(json.encodeToString(session).toByteArray())
        val output = file(origin)
        val stream = output.startWrite()
        try { stream.write(bytes); output.finishWrite(stream) }
        catch (error: Exception) { output.failWrite(stream); throw error }
    }
    @Synchronized fun clear(origin: String) { file(origin).delete() }
}
