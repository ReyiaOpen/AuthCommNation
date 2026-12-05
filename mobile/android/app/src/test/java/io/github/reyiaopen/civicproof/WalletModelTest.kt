package io.github.reyiaopen.civicproof

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import uniffi.civic_proof_mobile.SecretStore

/**
 * The app's model, run on this computer against the shared core. The screens only
 * call these functions and show the state, so this is the app without its screens.
 */
class WalletModelTest {
    private val text = "I think Denmark needs a broader discussion about digital sovereignty."

    private class Memory(var saved: String? = null) : SecretStore {
        override fun load(): String? = saved

        override fun save(wallet: String) {
            saved = wallet
        }
    }

    private fun model(store: SecretStore = Memory(), today: String = "2026-12-05") =
        WalletModel(store, policy = { "{}" }, io = Dispatchers.Unconfined, today = { today })

    @Test
    fun `a person gets a demo credential, signs a message and checks it`() = runBlocking {
        val model = model()
        model.open()
        assertEquals(false, model.state.value.status?.enrolled)

        model.sign(text)
        assertNotNull(model.state.value.error, "signing without a credential says why it did not work")
        assertNull(model.state.value.signed)

        model.enrollDemo()
        assertNull(model.state.value.error)
        assertEquals(true, model.state.value.status?.canSign)

        assertEquals(text, model.preview("  $text ")?.canonicalText)
        model.sign(text)
        val signed = assertNotNull(model.state.value.signed)
        assertTrue(signed.text.startsWith(text) && signed.text.endsWith(signed.marker))
        assertEquals(1, model.state.value.history.size)
        assertFalse(model.state.value.busy)

        model.check(signed.text)
        assertEquals("verified", model.state.value.checked?.single()?.status)
        model.check(signed.text.replace("broader", "narrower"))
        assertEquals("invalid", model.state.value.checked?.single()?.status)
        model.check("A message nobody signed.")
        assertEquals(emptyList(), model.state.value.checked)

        // Another phone, where the app was just installed, checks the message when its proof came along.
        val otherPhone = model()
        otherPhone.check(assertNotNull(signed.textWithProof))
        assertEquals("verified", otherPhone.state.value.checked?.single()?.status)
        assertEquals(true, otherPhone.state.value.checked?.single()?.proofCameWithMessage)
        otherPhone.check(signed.text)
        assertEquals("unavailable", otherPhone.state.value.checked?.single()?.status)
        assertEquals(signed.textWithProof, model.proofToSend(signed.marker)?.let { signed.text + "\n" + it })

        model.withdraw(signed.marker)
        assertTrue(model.state.value.history.isEmpty())
    }

    @Test
    fun `the wallet is still there when the app is opened again`() = runBlocking {
        val store = Memory()
        model(store).apply {
            open()
            enrollDemo()
            sign(text)
        }
        val later = model(store, today = "2027-01-10")
        later.open()
        assertEquals(true, later.state.value.status?.canSign)
        assertEquals("2027-01-31", later.state.value.status?.validUntil, "opening the app in a new month fetched the new credential")
        assertEquals(1, later.state.value.history.size)
    }

    @Test
    fun `a wallet that cannot be read is not replaced by an empty one without asking`() = runBlocking {
        val store = Memory("unreadable")
        val model = model(store)
        model.open()
        assertTrue(model.state.value.unreadable)
        assertEquals("unreadable", store.saved, "nothing was overwritten")

        model.startOver { store.saved = null }
        assertFalse(model.state.value.unreadable)
        assertEquals(false, model.state.value.status?.enrolled)
    }

    @Test
    fun `the phone works out a vector for a text by itself`() {
        val summary = model().vectorSummary("I strongly oppose the plan to close the local library.")
        assertEquals(256, summary.numbers)
        assertEquals("84ef29158501c0f0", summary.fingerprint)
    }
}
