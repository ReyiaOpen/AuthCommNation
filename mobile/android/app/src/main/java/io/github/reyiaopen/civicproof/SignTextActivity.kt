package io.github.reyiaopen.civicproof

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent

/**
 * "Sign with Civic Proof" in the menu that appears when text is selected in another
 * app. Shows the exact text, asks for approval, and hands the signed text back so
 * that it replaces the selection. Where the other app does not allow that, the
 * signed text is copied instead.
 */
class SignTextActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val app = application as CivicProofApplication
        val selected = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString().orEmpty()
        val readOnly = intent.getBooleanExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, false)
        setContent {
            SignSelectedText(
                model = app.model,
                selected = selected,
                onSigned = { signedText ->
                    if (readOnly) {
                        copyToClipboard(this, signedText)
                        Toast.makeText(this, "The signed text was copied.", Toast.LENGTH_LONG).show()
                    } else {
                        setResult(Activity.RESULT_OK, Intent().putExtra(Intent.EXTRA_PROCESS_TEXT, signedText))
                    }
                    app.model.clearSigned()
                    finish()
                },
                onOpenApp = {
                    startActivity(Intent(this, MainActivity::class.java))
                    finish()
                },
                onCancel = { finish() },
            )
        }
    }
}
