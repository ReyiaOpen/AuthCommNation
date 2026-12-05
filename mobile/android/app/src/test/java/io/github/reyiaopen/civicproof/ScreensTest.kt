package io.github.reyiaopen.civicproof

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import com.github.takahirom.roborazzi.captureScreenRoboImage
import java.io.File
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import uniffi.civic_proof_mobile.SecretStore

/**
 * The app's real screens, drawn and tapped on this computer, against the shared
 * core. No phone and no emulator is involved, so this shows that the screens do
 * what they should, not that the app runs on a device. It saves a picture of each
 * step in build/screens.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-420dpi")
class ScreensTest {
    @get:Rule
    val screen = createComposeRule()

    private val text = "I think Denmark needs a broader discussion about digital sovereignty."

    private class Memory(var saved: String? = null) : SecretStore {
        override fun load(): String? = saved

        override fun save(wallet: String) {
            saved = wallet
        }
    }

    private fun picture(name: String) {
        val folder = File(System.getProperty("civicproof.screens")).apply { mkdirs() }
        captureScreenRoboImage(File(folder, "$name.png").path)
    }

    @Test
    fun `a person gets a credential, signs a message and checks it, on the app's screens`() {
        val model = WalletModel(Memory(), policy = { "{}" }, io = Dispatchers.Unconfined, today = { "2026-12-05" })
        val incoming = MutableStateFlow<Incoming?>(null)
        screen.setContent {
            CivicProofApp(model, incoming, onIncomingHandled = { incoming.value = null }, eraseWallet = {})
        }

        // A new installation: no credential, and signing is not offered yet.
        screen.onNodeWithText("You need a credential before you can sign.").assertIsDisplayed()
        screen.onNodeWithText("Sign…").assertIsNotEnabled()
        picture("1-new")

        screen.onNodeWithText("Get a demo credential").performClick()
        screen.onNodeWithText("Your message").performTextInput(text)
        picture("2-written")

        // Nothing is signed before the exact text has been shown and approved.
        screen.onNodeWithText("Sign…").performClick()
        screen.onNodeWithText("Sign exactly this text?").assertIsDisplayed()
        assertEquals(0, model.state.value.history.size)
        picture("3-approve")
        screen.onNodeWithText("Approve and sign").performClick()

        screen.onNodeWithText("Signed. Post the text with its code:").performScrollTo().assertIsDisplayed()
        val signed = assertNotNull(model.state.value.signed)
        // In the demo the message can be handed over together with its proof.
        screen.onNodeWithText("Copy with proof").performScrollTo().assertIsDisplayed()
        screen.onNodeWithText("Share with proof").assertIsDisplayed()
        picture("4-signed")

        // The same message, checked.
        screen.onNodeWithTag("tab-Check").performClick()
        screen.onNodeWithText("A message with its code").performTextInput(signed.text)
        screen.onNodeWithTag("check-button").performClick()
        screen.onNodeWithText("Verified").performScrollTo().assertIsDisplayed()
        screen.onNodeWithText("DEMO").assertIsDisplayed()
        picture("5-verified")

        // A post shared from another app arrives on the same screen. This one was altered.
        incoming.value = Incoming.TextToCheck(signed.text.replace("broader", "narrower"))
        screen.onNodeWithText("Not the signed text").performScrollTo().assertIsDisplayed()
        picture("6-altered")

        screen.onNodeWithTag("tab-Wallet").performClick()
        screen.onNodeWithText("Messages you signed").assertIsDisplayed()
        screen.onNodeWithText("Withdraw the proof").performScrollTo().assertIsDisplayed()
        picture("7-wallet")
    }

    @Test
    fun `a message from another phone is checked when its proof came with it`() {
        fun phone() = WalletModel(Memory(), policy = { "{}" }, io = Dispatchers.Unconfined, today = { "2026-12-05" })
        // One phone signs.
        val signer = phone()
        val signed = kotlinx.coroutines.runBlocking {
            signer.enrollDemo()
            signer.sign(text)
            assertNotNull(signer.state.value.signed)
        }

        // Another phone, with the app just installed, gets the message shared to it: first the code alone.
        val incoming = MutableStateFlow<Incoming?>(Incoming.TextToCheck(signed.text))
        screen.setContent {
            CivicProofApp(phone(), incoming, onIncomingHandled = { incoming.value = null }, eraseWallet = {})
        }
        screen.onNodeWithText("Cannot be checked").performScrollTo().assertIsDisplayed()
        screen.onNodeWithText("Ask the sender to send the message together with its proof.", substring = true).performScrollTo().assertIsDisplayed()
        picture("9-from-another-phone-without-proof")

        // Then the message with its proof.
        incoming.value = Incoming.TextToCheck(assertNotNull(signed.textWithProof))
        screen.onNodeWithText("Verified").performScrollTo().assertIsDisplayed()
        screen.onNodeWithText("DEMO").assertIsDisplayed()
        screen.onNodeWithText("The proof came with the message.", substring = true).performScrollTo().assertIsDisplayed()
        picture("10-from-another-phone")
    }

    @Test
    fun `signing text selected in another app shows the exact text and hands the signed text back`() {
        val model = WalletModel(Memory(), policy = { "{}" }, io = Dispatchers.Unconfined, today = { "2026-12-05" })
        var handedBack: String? = null
        screen.setContent {
            SignSelectedText(model, selected = "  $text ", onSigned = { handedBack = it }, onOpenApp = {}, onCancel = {})
        }
        // Without a credential there is nothing to approve.
        screen.onNodeWithText("Open Civic Proof").assertIsDisplayed()

        kotlinx.coroutines.runBlocking { model.enrollDemo() }
        screen.onNodeWithText(text).assertIsDisplayed()
        picture("8-selected-text")
        assertEquals(null, handedBack)
        screen.onNodeWithText("Approve and sign").performClick()
        screen.waitForIdle()
        assertEquals(model.state.value.history.single().marker, handedBack?.substringAfterLast(' '))
    }
}
