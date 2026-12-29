package nl.g4d.girens

import android.content.Context
import android.os.StatFs
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import nl.g4d.girens.core.Device
import nl.g4d.girens.core.HostException
import nl.g4d.girens.core.KeyStore
import nl.g4d.girens.core.SettingsStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** The settings of the core, in the preferences of the app. */
class PreferenceSettings(context: Context, private val tv: Boolean = false) : SettingsStore {
    private val preferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    override fun read(key: String): String? = preferences.getString(key, null) ?: preferred(key)

    /**
     * What a television starts from, where that is not what a phone starts
     * from: it is at home on the network of the server, so files play as
     * they are, and with the player of Android, which hands the video of
     * the decoder straight to the screen.
     */
    private fun onTelevision(key: String): String? = when {
        !tv -> null
        key == "play-media-direct" || key == "system-player" -> "true"
        else -> null
    }

    /**
     * What holds until the user chooses. The player of Android tells what it
     * plays, so with that one files play as they are as far as they can.
     */
    private fun preferred(key: String): String? =
        onTelevision(key) ?: "true".takeIf { key == "play-media-direct" && read("system-player") == "true" }

    override fun write(key: String, value: String) {
        preferences.edit().putString(key, value).apply()
    }
}

/**
 * The tokens of the servers: in the preferences of the app, encrypted with
 * a key that the Android Keystore keeps and never hands out.
 */
class EncryptedKeys(context: Context) : KeyStore {
    private val preferences = context.getSharedPreferences("keys", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val store = java.security.KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build()
        )
        return generator.generateKey()
    }

    private inline fun <T> guarded(work: () -> T): T = try {
        work()
    } catch (err: Exception) {
        throw HostException.Failed(err.message ?: err.javaClass.simpleName)
    }

    override fun lookup(key: String): String? = guarded {
        val stored = preferences.getString(key, null) ?: return@guarded null
        val (iv, secret) = stored.split(':').map { Base64.decode(it, Base64.NO_WRAP) }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv))
        String(cipher.doFinal(secret), Charsets.UTF_8)
    }

    override fun store(key: String, label: String, token: String) = guarded {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val secret = cipher.doFinal(token.toByteArray(Charsets.UTF_8))
        val stored = listOf(cipher.iv, secret).joinToString(":") { Base64.encodeToString(it, Base64.NO_WRAP) }
        // Before the core goes on: it counts on the token being kept.
        preferences.edit().putString(key, stored).commit()
        Unit
    }

    override fun clear(key: String) = guarded {
        preferences.edit().remove(key).commit()
        Unit
    }

    private companion object {
        const val ALIAS = "girens-tokens"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
    }
}

class Storage : Device {
    override fun freeSpace(path: String): ULong? = try {
        StatFs(path).availableBytes.toULong()
    } catch (err: IllegalArgumentException) {
        null
    }
}
