package io.github.reyiaopen.civicproof

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import uniffi.civic_proof_mobile.Checked
import uniffi.civic_proof_mobile.SignPreview
import uniffi.civic_proof_mobile.SecretStore
import uniffi.civic_proof_mobile.SignedEntry
import uniffi.civic_proof_mobile.SignedMessage
import uniffi.civic_proof_mobile.Wallet
import uniffi.civic_proof_mobile.WalletStatus
import uniffi.civic_proof_mobile.commentFingerprint
import uniffi.civic_proof_mobile.commentVector
import uniffi.civic_proof_mobile.todayUtc

/** Everything the screens show. */
data class UiState(
    val status: WalletStatus? = null,
    val busy: Boolean = false,
    /** What went wrong with the last thing the person asked for, in words to show. */
    val error: String? = null,
    /** The saved wallet could not be read. The only way on is to start over. */
    val unreadable: Boolean = false,
    val signed: SignedMessage? = null,
    /** Null until something has been checked. Empty means the text carried no code. */
    val checked: List<Checked>? = null,
    val history: List<SignedEntry> = emptyList(),
)

/** What the phone worked out about a text, for itself. Nothing here is sent anywhere. */
data class VectorSummary(val numbers: Int, val fingerprint: String)

/**
 * The app's state, on top of the shared wallet. The screens call these functions
 * and show [state]. Every rule about credentials, signing and checking lives in the
 * shared core. This class only moves work off the main thread and turns failures
 * into a message.
 */
class WalletModel(
    private val store: SecretStore,
    /** The trust policy used when the wallet connects to an issuer and a proof store. */
    private val policy: () -> String,
    private val io: CoroutineDispatcher = Dispatchers.IO,
    private val today: () -> String = ::todayUtc,
) {
    private val _state = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = _state

    private var wallet: Wallet? = null

    /** Runs one request, showing that the app is busy and what went wrong if it failed. */
    private suspend fun run(work: (Wallet) -> Unit) {
        _state.update { it.copy(busy = true, error = null) }
        val failure = withContext(io) {
            try {
                val opened = wallet ?: Wallet.open(store).also { wallet = it }
                work(opened)
                val status = opened.status(today())
                val history = opened.history()
                _state.update { it.copy(status = status, history = history, unreadable = false) }
                null
            } catch (e: Exception) {
                if (wallet == null) _state.update { it.copy(unreadable = true) }
                e.message ?: "Something went wrong."
            }
        }
        _state.update { it.copy(busy = false, error = failure) }
    }

    /** Opens the saved wallet, and fetches this month's credential if a new month has begun. */
    suspend fun open() = run { it.renewIfDueQuietly() }

    private fun Wallet.renewIfDueQuietly() {
        // Not being able to renew right now is no reason to show an error at start-up.
        runCatching { renewIfDue(today()) }
    }

    suspend fun enrollDemo() = run { it.enrollDemo(today()) }

    /** The exact text a signature would cover. The screen shows it before asking for approval. */
    fun preview(text: String): SignPreview? = wallet?.preview(text)

    suspend fun sign(text: String) = run { opened ->
        _state.update { it.copy(signed = null) }
        val signed = opened.sign(text, today(), null, false)
        _state.update { it.copy(signed = signed) }
    }

    fun clearSigned() = _state.update { it.copy(signed = null) }

    suspend fun check(text: String) = run { opened ->
        _state.update { it.copy(checked = null) }
        val checked = opened.check(text, today(), null)
        _state.update { it.copy(checked = checked) }
    }

    fun clearChecked() = _state.update { it.copy(checked = null) }

    suspend fun withdraw(marker: String) = run { it.withdraw(marker) }

    /** The proof behind one of this wallet's demo messages, as text to send along with it. */
    fun proofToSend(marker: String): String? = wallet?.proofToSend(marker)

    suspend fun connect(issuerUrl: String, proofStoreUrl: String) = run { it.connect(issuerUrl, proofStoreUrl, policy()) }

    suspend fun useDemo() = run { it.useDemo() }

    /** Starts a sign-in and returns the address to open in a browser, or null if it could not start. */
    suspend fun beginSignIn(): String? {
        var url: String? = null
        run { url = it.beginSignIn() }
        return url
    }

    suspend fun finishSignIn(returnUrl: String) = run { it.finishSignIn(returnUrl, today()) }

    suspend fun requestNewPseudonym() = run { it.requestNewPseudonym(today()) }

    /** Forgets a wallet that cannot be read, after [erase] has deleted it. */
    suspend fun startOver(erase: () -> Unit) {
        withContext(io) { erase() }
        wallet = null
        _state.value = UiState()
        open()
    }

    fun dismissError() = _state.update { it.copy(error = null) }

    /** The vector of a text, made on this phone. */
    fun vectorSummary(text: String): VectorSummary = VectorSummary(commentVector(text).size, commentFingerprint(text))
}
