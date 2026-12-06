import CivicProofCore
import Foundation
import Observation

/// What the phone worked out about a text, for itself. Nothing here is sent anywhere.
public struct VectorSummary: Equatable, Sendable {
    public let numbers: Int
    public let fingerprint: String
}

/// The app's state, on top of the shared wallet. The screens call these functions
/// and show the properties. Every rule about credentials, signing and checking
/// lives in the shared core. This class only moves work off the main thread and
/// turns failures into a message.
@MainActor
@Observable
public final class WalletModel {
    public private(set) var status: WalletStatus?
    public private(set) var busy = false
    /// What went wrong with the last thing the person asked for, in words to show.
    public private(set) var error: String?
    /// The saved wallet could not be read. The only way on is to start over.
    public private(set) var unreadable = false
    public private(set) var signed: SignedMessage?
    /// Nil until something has been checked. Empty means the text carried no code.
    public private(set) var checked: [Checked]?
    public private(set) var history: [SignedEntry] = []

    private let store: SecretStore
    /// The trust policy used when the wallet connects to an issuer and a proof store.
    private let policy: @Sendable () -> String
    private let today: @Sendable () -> String
    private var wallet: Wallet?

    public init(store: SecretStore, policy: @escaping @Sendable () -> String, today: @escaping @Sendable () -> String = { todayUtc() }) {
        self.store = store
        self.policy = policy
        self.today = today
    }

    private struct Outcome<T: Sendable>: Sendable {
        var wallet: Wallet?
        var value: T?
        var status: WalletStatus?
        var history: [SignedEntry] = []
        var failure: String?
    }

    private nonisolated static func message(of error: Error) -> String {
        switch error {
        case let CivicProofError.Invalid(message), let CivicProofError.Unreachable(message), let CivicProofError.Refused(message):
            return message
        default:
            return "Something went wrong."
        }
    }

    /// Runs one request off the main thread, showing that the app is busy and what went wrong if it failed.
    @discardableResult
    private func run<T: Sendable>(_ work: @escaping @Sendable (Wallet) throws -> T) async -> T? {
        busy = true
        error = nil
        let store = self.store
        let today = self.today
        let held = self.wallet
        let outcome: Outcome<T> = await Task.detached {
            var outcome = Outcome<T>()
            do {
                let wallet = try held ?? Wallet.open(store: store)
                outcome.wallet = wallet
                outcome.value = try work(wallet)
                outcome.status = try wallet.status(today: today())
                outcome.history = wallet.history()
            } catch {
                outcome.failure = WalletModel.message(of: error)
            }
            return outcome
        }.value

        if let opened = outcome.wallet {
            wallet = opened
            unreadable = false
        } else {
            unreadable = true
        }
        if let status = outcome.status {
            self.status = status
            history = outcome.history
        }
        error = outcome.failure
        busy = false
        return outcome.failure == nil ? outcome.value : nil
    }

    /// Opens the saved wallet, and fetches this month's credential if a new month has begun.
    public func open() async {
        let today = self.today
        await run { wallet in
            // Not being able to renew right now is no reason to show an error at start-up.
            _ = try? wallet.renewIfDue(today: today())
        }
    }

    public func enrollDemo() async {
        let today = self.today
        await run { _ = try $0.enrollDemo(today: today()) }
    }

    /// The exact text a signature would cover. The screen shows it before asking for approval.
    public func preview(_ text: String) -> SignPreview? {
        wallet?.preview(text: text)
    }

    public func sign(_ text: String) async {
        signed = nil
        let today = self.today
        signed = await run { try $0.sign(text: text, today: today(), context: nil, lasting: false) }
    }

    public func clearSigned() {
        signed = nil
    }

    public func check(_ text: String) async {
        checked = nil
        let today = self.today
        checked = await run { try $0.check(text: text, today: today(), expectedContext: nil) }
    }

    public func clearChecked() {
        checked = nil
    }

    public func withdraw(_ marker: String) async {
        await run { try $0.withdraw(marker: marker) }
    }

    /// The proof behind one of this wallet's demo messages, as text to send along with it.
    public func proofToSend(_ marker: String) -> String? {
        wallet?.proofToSend(marker: marker)
    }

    public func connect(issuerUrl: String, proofStoreUrl: String) async {
        let policy = self.policy
        await run { try $0.connect(issuerUrl: issuerUrl, proofStoreUrl: proofStoreUrl, policyJson: policy()) }
    }

    public func useDemo() async {
        await run { try $0.useDemo() }
    }

    /// Starts a sign-in and returns the address to open in the system's sign-in sheet, or nil if it could not start.
    public func beginSignIn() async -> URL? {
        let address = await run { try $0.beginSignIn() }
        return address.flatMap(URL.init(string:))
    }

    public func finishSignIn(returnUrl: String) async {
        let today = self.today
        await run { _ = try $0.finishSignIn(returnUrl: returnUrl, today: today()) }
    }

    public func requestNewPseudonym() async {
        let today = self.today
        await run { _ = try $0.requestNewPseudonym(today: today()) }
    }

    /// Forgets a wallet that cannot be read, after `erase` has deleted it.
    public func startOver(erase: @escaping @Sendable () -> Void) async {
        await Task.detached { erase() }.value
        wallet = nil
        status = nil
        signed = nil
        checked = nil
        history = []
        unreadable = false
        await open()
    }

    public func dismissError() {
        error = nil
    }

    /// The vector of a text, made on this phone.
    public nonisolated func vectorSummary(_ text: String) -> VectorSummary {
        VectorSummary(numbers: commentVector(text: text).count, fingerprint: commentFingerprint(text: text))
    }
}
