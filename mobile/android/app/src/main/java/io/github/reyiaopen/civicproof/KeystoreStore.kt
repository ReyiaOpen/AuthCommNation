package io.github.reyiaopen.civicproof

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.io.IOException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.civic_proof_mobile.SecretStore

/**
 * Keeps the wallet on this device, encrypted under a key that the Android Keystore
 * holds and never hands out. The file is left out of backups and device transfers.
 *
 * The key is not yet tied to a fingerprint or the screen lock: any code running as
 * this app can use it. That is a known gap (see docs/mobile-apps.md).
 */
class KeystoreStore(context: Context) : SecretStore {
    private val file = File(context.noBackupFilesDir, "wallet.bin")

    private fun key(): SecretKey {
        val keyStore = KeyStore.getInstance(PROVIDER).apply { load(null) }
        (keyStore.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER).run {
            init(spec)
            generateKey()
        }
    }

    @Synchronized
    override fun load(): String? {
        if (!file.exists()) return null
        return try {
            val bytes = file.readBytes()
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, IV_LENGTH))
            String(cipher.doFinal(bytes, IV_LENGTH, bytes.size - IV_LENGTH), Charsets.UTF_8)
        } catch (e: Exception) {
            // The wallet then refuses to open, and the app offers to start over.
            UNREADABLE
        }
    }

    @Synchronized
    override fun save(wallet: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val next = File(file.parentFile, file.name + ".next")
        next.writeBytes(cipher.iv + cipher.doFinal(wallet.toByteArray(Charsets.UTF_8)))
        if (!next.renameTo(file)) throw IOException("The wallet could not be saved.")
    }

    /** Deletes the saved wallet. Used only when it cannot be read any more. */
    @Synchronized
    fun erase() {
        file.delete()
    }

    private companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val ALIAS = "civic-proof-wallet"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_LENGTH = 12
        const val UNREADABLE = "unreadable"
    }
}
