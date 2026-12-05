package io.github.reyiaopen.civicproof

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import uniffi.civic_proof_mobile.Checked
import uniffi.civic_proof_mobile.SignPreview
import uniffi.civic_proof_mobile.WalletStatus

private val Green = Color(0xFF0B6B47)
private val Red = Color(0xFFA32020)
private val Amber = Color(0xFF765600)
private val PaleGreen = Color(0xFFD9EFE4)
private val PaleRed = Color(0xFFF6DADA)
private val PaleAmber = Color(0xFFF6EBC6)

fun copyToClipboard(context: Context, text: String) {
    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Civic Proof", text))
}

private fun clipboardText(context: Context): String =
    context.getSystemService(ClipboardManager::class.java).primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()

private fun share(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, null))
}

@Composable
private fun Theme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = lightColorScheme(primary = Green), content = content)
}

@Composable
fun CivicProofApp(model: WalletModel, incoming: StateFlow<Incoming?>, onIncomingHandled: () -> Unit, eraseWallet: () -> Unit) {
    val state by model.state.collectAsState()
    val request by incoming.collectAsState()
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable { mutableIntStateOf(0) }
    var draft by rememberSaveable { mutableStateOf("") }
    var toCheck by rememberSaveable { mutableStateOf("") }

    LaunchedEffect(Unit) { model.open() }
    LaunchedEffect(request) {
        when (val arrived = request) {
            is Incoming.TextToCheck -> {
                onIncomingHandled()
                toCheck = arrived.text
                tab = 1
                model.check(arrived.text)
            }
            is Incoming.SignInReturn -> {
                onIncomingHandled()
                tab = 2
                model.finishSignIn(arrived.url)
            }
            null -> Unit
        }
    }

    Theme {
        Scaffold(
            topBar = {
                Column {
                    Surface(color = Green, modifier = Modifier.fillMaxWidth()) {
                        Text("Civic Proof", color = Color.White, style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(16.dp))
                    }
                    Surface(color = PaleAmber, modifier = Modifier.fillMaxWidth()) {
                        Text(
                            "Research prototype. Nothing here is connected to MitID or any real identity.",
                            color = Amber,
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                        )
                    }
                    if (state.busy) LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                }
            },
            bottomBar = {
                NavigationBar {
                    listOf("Write" to "✎", "Check" to "✓", "Wallet" to "◍").forEachIndexed { index, (label, glyph) ->
                        NavigationBarItem(
                            selected = tab == index,
                            onClick = { tab = index },
                            icon = { Text(glyph) },
                            label = { Text(label) },
                            modifier = Modifier.testTag("tab-$label"),
                        )
                    }
                }
            },
        ) { padding ->
            Column(
                modifier = Modifier.padding(padding).fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                state.error?.let { Notice(it, PaleRed, Red, action = "Dismiss", onAction = model::dismissError) }
                when {
                    state.unreadable -> Unreadable(onStartOver = { scope.launch { model.startOver(eraseWallet) } })
                    tab == 0 -> WriteScreen(state, model, draft, onDraft = { draft = it; model.clearSigned() })
                    tab == 1 -> CheckScreen(state, model, toCheck, onText = { toCheck = it; model.clearChecked() })
                    else -> WalletScreen(state, model)
                }
            }
        }
    }
}

@Composable
private fun Notice(text: String, background: Color, foreground: Color, action: String? = null, onAction: () -> Unit = {}) {
    Card(colors = CardDefaults.cardColors(containerColor = background), modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp)) {
            Text(text, color = foreground)
            if (action != null) TextButton(onClick = onAction) { Text(action) }
        }
    }
}

@Composable
private fun Unreadable(onStartOver: () -> Unit) {
    Notice(
        "The wallet saved on this phone cannot be read. Starting over deletes it. You then get a new credential, under a new pseudonym.",
        PaleRed,
        Red,
    )
    Button(onClick = onStartOver) { Text("Start over") }
}

/** Shown wherever a credential is needed and there is none. */
@Composable
private fun NeedsCredential(status: WalletStatus?, model: WalletModel, busy: Boolean) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    if (status == null) return
    val reason = when {
        !status.enrolled -> "You need a credential before you can sign."
        status.needsSignIn -> "Your credential has run out. Sign in again to carry on under the same pseudonym."
        status.startsOn != null -> "Your new pseudonym starts on ${status.startsOn}. Until then this wallet cannot sign."
        else -> return
    }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(reason)
            if (status.startsOn == null) {
                if (status.demo) {
                    Text("The built-in demo gives you one without any sign-in. It proves nothing about you.", style = MaterialTheme.typography.bodySmall)
                    Button(enabled = !busy, onClick = { scope.launch { model.enrollDemo() } }) { Text("Get a demo credential") }
                } else {
                    Button(enabled = !busy, onClick = {
                        scope.launch { model.beginSignIn()?.let { context.startActivity(Intent(Intent.ACTION_VIEW, it.toUri())) } }
                    }) { Text("Sign in at the issuer") }
                }
            }
        }
    }
}

/** Asks for approval of the exact text. Nothing is signed before this is confirmed. */
@Composable
private fun ApproveDialog(preview: SignPreview, onApprove: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text("Sign exactly this text?") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Surface(color = Color(0xFFF3F6F5), shape = RoundedCornerShape(8.dp)) {
                    Text(preview.canonicalText, modifier = Modifier.padding(12.dp).verticalScroll(rememberScrollState()))
                }
                preview.warnings.forEach { Text("Warning: $it", color = Red, style = MaterialTheme.typography.bodySmall) }
                Text("Your signature says that a registered person approved this text. It does not say who you are.", style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = { Button(onClick = onApprove) { Text("Approve and sign") } },
        dismissButton = { TextButton(onClick = onCancel) { Text("Cancel") } },
    )
}

@Composable
private fun WriteScreen(state: UiState, model: WalletModel, draft: String, onDraft: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var approving by remember { mutableStateOf<SignPreview?>(null) }

    NeedsCredential(state.status, model, state.busy)
    OutlinedTextField(
        value = draft,
        onValueChange = onDraft,
        label = { Text("Your message") },
        minLines = 5,
        maxLines = 12,
        modifier = Modifier.fillMaxWidth(),
    )
    Button(
        enabled = draft.isNotBlank() && state.status?.canSign == true && !state.busy,
        onClick = { approving = model.preview(draft) },
    ) { Text("Sign…") }

    approving?.let { preview ->
        ApproveDialog(
            preview,
            onApprove = {
                approving = null
                scope.launch { model.sign(draft) }
            },
            onCancel = { approving = null },
        )
    }

    state.signed?.let { signed ->
        Card(colors = CardDefaults.cardColors(containerColor = PaleGreen), modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Signed. Post the text with its code:", color = Green, fontWeight = FontWeight.Bold)
                SelectionContainer { Text(signed.text) }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { copyToClipboard(context, signed.text) }) { Text("Copy") }
                    OutlinedButton(onClick = { share(context, signed.text) }) { Text("Share") }
                }
                signed.textWithProof?.let { withProof ->
                    Text(
                        "Built-in demo: there is no proof store, so the code alone cannot be checked by anyone else. " +
                            "To let another phone with this app check the message, send it together with its proof. " +
                            "The proof is a long line of letters, about 1,500 characters.",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { copyToClipboard(context, withProof) }) { Text("Copy with proof") }
                        OutlinedButton(onClick = { share(context, withProof) }) { Text("Share with proof") }
                    }
                }
            }
        }
    }

    if (draft.isNotBlank()) {
        val summary = remember(draft) { model.vectorSummary(draft) }
        Text(
            "Worked out on this phone: ${summary.numbers} numbers that describe the wording (fingerprint ${summary.fingerprint}). They stay here and are sent nowhere.",
            style = MaterialTheme.typography.bodySmall,
            color = Color.Gray,
        )
    }
}

@Composable
private fun CheckScreen(state: UiState, model: WalletModel, text: String, onText: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    OutlinedTextField(
        value = text,
        onValueChange = onText,
        label = { Text("A message with its code") },
        minLines = 5,
        // A message that comes with its proof is long. The box scrolls instead of pushing the result away.
        maxLines = 8,
        modifier = Modifier.fillMaxWidth(),
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(
            enabled = text.isNotBlank() && !state.busy,
            onClick = { scope.launch { model.check(text) } },
            modifier = Modifier.testTag("check-button"),
        ) { Text("Check") }
        OutlinedButton(onClick = { onText(clipboardText(context)) }) { Text("Paste") }
    }
    Text(
        "You can also share a post to Civic Proof from another app. A message from another phone in the built-in demo can be checked if its proof came with it.",
        style = MaterialTheme.typography.bodySmall,
        color = Color.Gray,
    )

    state.checked?.let { results ->
        if (results.isEmpty()) {
            Notice("No code was found. This message is not signed. That says nothing about whether it is true.", PaleAmber, Amber)
        }
        results.forEach { Result(it) }
    }
}

@Composable
private fun Result(checked: Checked) {
    val (background, foreground) = when (checked.status) {
        "verified" -> PaleGreen to Green
        "invalid", "revoked" -> PaleRed to Red
        else -> PaleAmber to Amber
    }
    Card(colors = CardDefaults.cardColors(containerColor = background), modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(checked.headline, color = foreground, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleMedium)
                if (checked.demo) {
                    Box(Modifier.background(Amber, RoundedCornerShape(4.dp))) {
                        Text("DEMO", color = Color.White, style = MaterialTheme.typography.labelSmall, modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp))
                    }
                }
            }
            Text(checked.detail)
            checked.issuerName?.let { Text("Issuer: $it", style = MaterialTheme.typography.bodySmall) }
            checked.signedOn?.let { Text("Signed on $it", style = MaterialTheme.typography.bodySmall) }
            checked.tag?.let {
                val kind = if (checked.lastingTag) "Tag on this platform" else "Tag for that day"
                Text("$kind: ${it.take(12)}…", style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
            }
            Surface(color = Color.White.copy(alpha = 0.6f), shape = RoundedCornerShape(6.dp)) {
                Text(checked.content, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(8.dp))
            }
        }
    }
}

@Composable
private fun WalletScreen(state: UiState, model: WalletModel) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val status = state.status ?: return
    var issuerUrl by rememberSaveable { mutableStateOf("") }
    var proofStoreUrl by rememberSaveable { mutableStateOf("") }

    NeedsCredential(status, model, state.busy)

    if (status.enrolled) {
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(status.claimLabel ?: "Credential", fontWeight = FontWeight.Bold)
                status.issuerName?.let { Text("From: $it") }
                Text("Valid ${status.validFrom} to ${status.validUntil}")
                if (status.demo) {
                    Text("A new one is made by itself each month, with the same pseudonym.", style = MaterialTheme.typography.bodySmall)
                } else {
                    status.eligibleUntil?.let { Text("Renews by itself each month until $it. Then you sign in again.", style = MaterialTheme.typography.bodySmall) }
                    if (status.pseudonymsUsed != null && status.pseudonymsMax != null) {
                        Text("Pseudonym ${status.pseudonymsUsed} of the ${status.pseudonymsMax} allowed this year.", style = MaterialTheme.typography.bodySmall)
                    }
                    if (status.changeRequested) Text("A new pseudonym has been asked for. It starts with a later credential.", style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        if (status.demo) {
            OutlinedButton(enabled = !state.busy, onClick = { scope.launch { model.enrollDemo() } }) { Text("Get a new demo credential (new pseudonym)") }
        } else {
            OutlinedButton(enabled = !state.busy && !status.changeRequested, onClick = { scope.launch { model.requestNewPseudonym() } }) {
                Text("Ask for a new pseudonym")
            }
        }
    }

    Text("Messages you signed", style = MaterialTheme.typography.titleMedium)
    if (state.history.isEmpty()) Text("None yet.", color = Color.Gray)
    state.history.forEach { entry ->
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.padding(12.dp)) {
                Text(entry.preview)
                Text("Signed on ${entry.signedOn}", style = MaterialTheme.typography.bodySmall, color = Color.Gray)
                if (status.demo) {
                    // The proof of an earlier message, to send to someone who already has the message.
                    TextButton(onClick = { model.proofToSend(entry.marker)?.let { copyToClipboard(context, it) } }) { Text("Copy its proof") }
                }
                TextButton(enabled = !state.busy, onClick = { scope.launch { model.withdraw(entry.marker) } }) { Text("Withdraw the proof") }
            }
        }
    }

    Text("Where the credential comes from", style = MaterialTheme.typography.titleMedium)
    if (status.demo) {
        Text(
            "The built-in demo. A stand-in issuer inside this app hands out demo credentials, and proofs stay on this phone " +
                "unless you send one along with its message. Another phone with this app can then check it. " +
                "To sign messages that anyone can check from the code alone, connect to an issuer and a proof store.",
            style = MaterialTheme.typography.bodySmall,
        )
        OutlinedTextField(value = issuerUrl, onValueChange = { issuerUrl = it }, label = { Text("Issuer address") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(value = proofStoreUrl, onValueChange = { proofStoreUrl = it }, label = { Text("Proof store address") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        Text("Connecting replaces what this wallet holds. It trusts the demo issuer and proof store of this project.", style = MaterialTheme.typography.bodySmall)
        OutlinedButton(
            enabled = issuerUrl.isNotBlank() && proofStoreUrl.isNotBlank() && !state.busy,
            onClick = { scope.launch { model.connect(issuerUrl, proofStoreUrl) } },
        ) { Text("Connect") }
    } else {
        Text("Issuer: ${status.issuerUrl}\nProof store: ${status.proofStoreUrl}", style = MaterialTheme.typography.bodySmall)
        if (status.enrolled) {
            OutlinedButton(enabled = !state.busy, onClick = {
                scope.launch { model.beginSignIn()?.let { context.startActivity(Intent(Intent.ACTION_VIEW, it.toUri())) } }
            }) { Text("Sign in again") }
        }
        OutlinedButton(enabled = !state.busy, onClick = { scope.launch { model.useDemo() } }) { Text("Back to the built-in demo") }
    }
}

/** The screen behind "Sign with Civic Proof" in another app's text menu. */
@Composable
fun SignSelectedText(model: WalletModel, selected: String, onSigned: (String) -> Unit, onOpenApp: () -> Unit, onCancel: () -> Unit) {
    val state by model.state.collectAsState()
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) {
        model.clearSigned()
        model.open()
    }
    LaunchedEffect(state.signed) { state.signed?.let { onSigned(it.text) } }

    Theme {
        Scaffold { padding ->
            Column(
                modifier = Modifier.padding(padding).fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text("Sign with Civic Proof", style = MaterialTheme.typography.titleLarge)
                if (state.busy) LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                state.error?.let { Notice(it, PaleRed, Red) }
                val status = state.status
                // The preview is read once the wallet is open.
                val preview = remember(status, selected) { model.preview(selected) }
                when {
                    status == null -> Unit
                    !status.canSign -> {
                        Text("This wallet cannot sign yet. Open Civic Proof and get a credential first.")
                        Button(onClick = onOpenApp) { Text("Open Civic Proof") }
                    }
                    preview == null || preview.canonicalText.isEmpty() -> Text("There is no text to sign.")
                    else -> {
                        Text("You are about to sign exactly this text:")
                        Surface(color = Color(0xFFF3F6F5), shape = RoundedCornerShape(8.dp)) {
                            Text(preview.canonicalText, modifier = Modifier.padding(12.dp))
                        }
                        preview.warnings.forEach { Text("Warning: $it", color = Red, style = MaterialTheme.typography.bodySmall) }
                        Text("Your signature says that a registered person approved this text. It does not say who you are.", style = MaterialTheme.typography.bodySmall)
                        Button(enabled = !state.busy, onClick = { scope.launch { model.sign(selected) } }) { Text("Approve and sign") }
                    }
                }
                TextButton(onClick = onCancel) { Text("Cancel") }
            }
        }
    }
}
