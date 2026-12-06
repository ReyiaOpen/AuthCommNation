package io.github.reyiaopen.civicproof

import android.app.Application

/** Holds the one wallet model that every screen of the app shares. */
class CivicProofApplication : Application() {
    val store by lazy { KeystoreStore(this) }

    val model by lazy {
        WalletModel(store, policy = { assets.open("demo-trust-policy.json").bufferedReader().use { it.readText() } })
    }
}
