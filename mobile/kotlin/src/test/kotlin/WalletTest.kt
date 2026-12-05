import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue
import uniffi.civic_proof_mobile.CivicProofException
import uniffi.civic_proof_mobile.SecretStore
import uniffi.civic_proof_mobile.Wallet
import uniffi.civic_proof_mobile.todayUtc

/**
 * Drives the shared wallet from Kotlin, the way the Android app does. The app's
 * encrypted storage is replaced by memory, written in Kotlin, so the test also
 * shows that the core can call back into the app.
 */
class WalletTest {
    private val text = "I think Denmark needs a broader discussion about digital sovereignty."
    private val day = "2026-12-05"

    private class Memory : SecretStore {
        var saved: String? = null
        var saves = 0

        override fun load(): String? = saved

        override fun save(wallet: String) {
            saved = wallet
            saves++
        }
    }

    @Test
    fun `the built-in demo signs and checks with nothing but the phone`() {
        val store = Memory()
        val wallet = Wallet.open(store)
        assertTrue(wallet.status(day).demo)
        assertFalse(wallet.status(day).enrolled)
        assertFailsWith<CivicProofException.Invalid> { wallet.sign(text, day, null, false) }
        assertEquals(0, store.saves, "a failed call saves nothing")

        val status = wallet.enrollDemo(day)
        assertTrue(status.enrolled && status.canSign)
        assertEquals("2026-12-31", status.validUntil)
        assertEquals(1, store.saves, "the core handed the wallet to Kotlin to keep")

        assertEquals(text, wallet.preview("  $text  ").canonicalText)
        val signed = wallet.sign(text, day, null, false)
        assertEquals("$text ${signed.marker}", signed.text)
        assertFalse(signed.checkableByOthers)

        val checked = wallet.check(signed.text, day, null).single()
        assertEquals("verified", checked.status)
        assertEquals("Verified", checked.headline)
        assertTrue(checked.demo, "a demo result says that it is one")
        assertEquals("content_mismatch", wallet.check(signed.text.replace("broader", "narrower"), day, null).single().reason)
        assertTrue(wallet.check(text, day, null).isEmpty())
        assertEquals(signed.marker, wallet.history().single().marker)

        // Another phone in the demo checks the message when its proof is sent along, and not from the code alone.
        val otherPhone = Wallet.open(Memory())
        val withProof = signed.textWithProof!!
        val elsewhere = otherPhone.check(withProof, day, null).single()
        assertEquals("verified", elsewhere.status)
        assertTrue(elsewhere.demo && elsewhere.proofCameWithMessage)
        assertEquals("proof_not_found", otherPhone.check(signed.text, day, null).single().reason)
        assertEquals("content_mismatch", otherPhone.check(withProof.replace("broader", "narrower"), day, null).single().reason)
        assertEquals(withProof, signed.text + "\n" + wallet.proofToSend(signed.marker))

        // The app is closed and opened again, a month later: the wallet Kotlin kept still works.
        val reopened = Wallet.open(store)
        assertTrue(reopened.status("2027-01-10").canSign)
        assertEquals("verified", reopened.check(reopened.sign(text, "2027-01-10", null, false).text, "2027-01-10", null).single().status)
        assertEquals("ok_historical", reopened.check(signed.text, "2027-01-10", null).single().reason)

        reopened.withdraw(signed.marker)
        assertEquals("unavailable", reopened.check(signed.text, "2027-01-10", null).single().status)
    }

    @Test
    fun `a connected wallet works with a running issuer and proof store`() {
        val issuer = System.getProperty("civicproof.issuerUrl")
        val proofStore = System.getProperty("civicproof.storeUrl")
        assertTrue(issuer.isNotEmpty() && proofStore.isNotEmpty(), "run this through scripts/test-mobile-bindings.sh, which starts the servers")
        val policy = File(System.getProperty("civicproof.policy")).readText()
        val today = todayUtc()

        val wallet = Wallet.open(Memory())
        wallet.connect(issuer, proofStore, policy)
        assertTrue(wallet.beginSignIn().startsWith("$issuer/authorize?redirect_uri=civicproof%3A%2F%2Fwallet%2Fenroll&state="))
        assertFailsWith<CivicProofException.Refused> { wallet.signInAsTestIdentity("bo", today) }
        val status = wallet.signInAsTestIdentity("anna", today)
        assertTrue(status.canSign)
        assertEquals(1u, status.pseudonymsUsed)

        val signed = wallet.sign(text, today, null, false)
        assertTrue(signed.checkableByOthers)

        // Another phone, another person.
        val reader = Wallet.open(Memory())
        reader.connect(issuer, proofStore, policy)
        reader.signInAsTestIdentity("dana", today)
        val seen = reader.check(signed.text, today, null).single()
        assertEquals("verified", seen.status)
        assertNotEquals(seen.tag, reader.check(reader.sign(text, today, null, false).text, today, null).single().tag)

        wallet.withdraw(signed.marker)
        assertEquals("proof_withdrawn", reader.check(signed.text, today, null).single().reason)

        // Nothing listens here: the call fails as unreachable and nothing is signed.
        val lost = Wallet.open(Memory())
        lost.connect("http://127.0.0.1:9", "http://127.0.0.1:9", policy)
        assertFailsWith<CivicProofException.Unreachable> { lost.signInAsTestIdentity("anna", today) }
    }
}
