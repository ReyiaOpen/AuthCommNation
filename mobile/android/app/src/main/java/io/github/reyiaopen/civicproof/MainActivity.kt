package io.github.reyiaopen.civicproof

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import kotlinx.coroutines.flow.MutableStateFlow

/** Something that reached the app from outside: a text to check, or the way back from a sign-in. */
sealed interface Incoming {
    data class TextToCheck(val text: String) : Incoming

    data class SignInReturn(val url: String) : Incoming
}

class MainActivity : ComponentActivity() {
    private val incoming = MutableStateFlow<Incoming?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val app = application as CivicProofApplication
        if (savedInstanceState == null) handle(intent)
        setContent {
            CivicProofApp(app.model, incoming, onIncomingHandled = { incoming.value = null }, eraseWallet = app.store::erase)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handle(intent)
    }

    private fun handle(intent: Intent?) {
        when (intent?.action) {
            // A post shared from another app, or text selected in one: check it.
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)
            Intent.ACTION_PROCESS_TEXT -> intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
            else -> null
        }?.let { incoming.value = Incoming.TextToCheck(it) }

        // The issuer sending the person back after a sign-in.
        val data = intent?.data
        if (intent?.action == Intent.ACTION_VIEW && data?.scheme == "civicproof") {
            incoming.value = Incoming.SignInReturn(data.toString())
        }
    }
}
