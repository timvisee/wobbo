package com.timvisee.wobbo.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Keeps secrets unreadable outside of this app and device. */
interface Vault {
    fun close(secret: String): ByteArray

    /** Nothing when the key is gone, and then people have to sign in again. */
    fun open(closed: ByteArray): String?
}

/** With a key that never leaves the hardware of the device. */
class KeystoreVault : Vault {
    private val key: SecretKey by lazy {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        store.getKey(NAME, null) as SecretKey? ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
            init(
                KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build(),
            )
            generateKey()
        }
    }

    override fun close(secret: String): ByteArray = Cipher.getInstance(CIPHER).run {
        init(Cipher.ENCRYPT_MODE, key)
        iv + doFinal(secret.encodeToByteArray())
    }

    override fun open(closed: ByteArray): String? = try {
        Cipher.getInstance(CIPHER).run {
            init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, closed, 0, IV))
            doFinal(closed, IV, closed.size - IV).decodeToString()
        }
    } catch (error: GeneralSecurityException) {
        null
    }

    private companion object {
        const val NAME = "sessions"
        const val CIPHER = "AES/GCM/NoPadding"
        const val IV = 12
    }
}
