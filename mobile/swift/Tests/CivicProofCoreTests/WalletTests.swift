import CivicProofCore
import Foundation
import XCTest

/// Drives the shared wallet from Swift, the way the iPhone app does. The Keychain
/// is replaced by memory, written in Swift, so the test also shows that the core
/// can call back into the app.
final class WalletTests: XCTestCase {
    private let text = "I think Denmark needs a broader discussion about digital sovereignty."
    private let day = "2026-12-05"

    private final class Memory: SecretStore, @unchecked Sendable {
        private let lock = NSLock()
        private var saved: String?
        private(set) var saves = 0

        func load() -> String? {
            lock.lock()
            defer { lock.unlock() }
            return saved
        }

        func save(wallet: String) {
            lock.lock()
            defer { lock.unlock() }
            saved = wallet
            saves += 1
        }
    }

    func testTheBuiltInDemoSignsAndChecksWithNothingButThePhone() throws {
        let store = Memory()
        let wallet = try Wallet.open(store: store)
        XCTAssertTrue(try wallet.status(today: day).demo)
        XCTAssertFalse(try wallet.status(today: day).enrolled)
        XCTAssertThrowsError(try wallet.sign(text: text, today: day, context: nil, lasting: false))
        XCTAssertEqual(store.saves, 0, "a failed call saves nothing")

        let status = try wallet.enrollDemo(today: day)
        XCTAssertTrue(status.enrolled && status.canSign)
        XCTAssertEqual(status.validUntil, "2026-12-31")
        XCTAssertEqual(store.saves, 1, "the core handed the wallet to Swift to keep")

        XCTAssertEqual(wallet.preview(text: "  \(text)  ").canonicalText, text)
        let signed = try wallet.sign(text: text, today: day, context: nil, lasting: false)
        XCTAssertEqual(signed.text, "\(text) \(signed.marker)")
        XCTAssertFalse(signed.checkableByOthers)

        let checked = try XCTUnwrap(try wallet.check(text: signed.text, today: day, expectedContext: nil).first)
        XCTAssertEqual(checked.status, "verified")
        XCTAssertEqual(checked.headline, "Verified")
        XCTAssertTrue(checked.demo, "a demo result says that it is one")
        let altered = signed.text.replacingOccurrences(of: "broader", with: "narrower")
        XCTAssertEqual(try wallet.check(text: altered, today: day, expectedContext: nil).first?.reason, "content_mismatch")
        XCTAssertTrue(try wallet.check(text: text, today: day, expectedContext: nil).isEmpty)
        XCTAssertEqual(wallet.history().first?.marker, signed.marker)

        // Another phone in the demo checks the message when its proof is sent along, and not from the code alone.
        let otherPhone = try Wallet.open(store: Memory())
        let withProof = try XCTUnwrap(signed.textWithProof)
        let elsewhere = try XCTUnwrap(try otherPhone.check(text: withProof, today: day, expectedContext: nil).first)
        XCTAssertEqual(elsewhere.status, "verified")
        XCTAssertTrue(elsewhere.demo && elsewhere.proofCameWithMessage)
        XCTAssertEqual(try otherPhone.check(text: signed.text, today: day, expectedContext: nil).first?.reason, "proof_not_found")
        let alteredWithProof = withProof.replacingOccurrences(of: "broader", with: "narrower")
        XCTAssertEqual(try otherPhone.check(text: alteredWithProof, today: day, expectedContext: nil).first?.reason, "content_mismatch")
        XCTAssertEqual(withProof, signed.text + "\n" + (wallet.proofToSend(marker: signed.marker) ?? ""))

        // The app is closed and opened again, a month later: the wallet Swift kept still works.
        let reopened = try Wallet.open(store: store)
        let january = "2027-01-10"
        XCTAssertTrue(try reopened.status(today: january).canSign)
        let again = try reopened.sign(text: text, today: january, context: nil, lasting: false)
        XCTAssertEqual(try reopened.check(text: again.text, today: january, expectedContext: nil).first?.status, "verified")
        XCTAssertEqual(try reopened.check(text: signed.text, today: january, expectedContext: nil).first?.reason, "ok_historical")

        try reopened.withdraw(marker: signed.marker)
        XCTAssertEqual(try reopened.check(text: signed.text, today: january, expectedContext: nil).first?.status, "unavailable")
    }

    func testAConnectedWalletWorksWithARunningIssuerAndProofStore() throws {
        let environment = ProcessInfo.processInfo.environment
        let issuer = try XCTUnwrap(environment["CIVIC_PROOF_ISSUER_URL"], "run this through scripts/test-mobile-bindings.sh, which starts the servers")
        let proofStore = try XCTUnwrap(environment["CIVIC_PROOF_STORE_URL"])
        let policy = try String(contentsOfFile: try XCTUnwrap(environment["CIVIC_PROOF_POLICY"]), encoding: .utf8)
        let today = todayUtc()

        let wallet = try Wallet.open(store: Memory())
        try wallet.connect(issuerUrl: issuer, proofStoreUrl: proofStore, policyJson: policy)
        XCTAssertTrue(try wallet.beginSignIn().hasPrefix("\(issuer)/authorize?redirect_uri=civicproof%3A%2F%2Fwallet%2Fenroll&state="))
        XCTAssertThrowsError(try wallet.signInAsTestIdentity(identity: "bo", today: today)) { error in
            guard case CivicProofError.Refused = error else { return XCTFail("expected a refusal, got \(error)") }
        }
        let status = try wallet.signInAsTestIdentity(identity: "anna", today: today)
        XCTAssertTrue(status.canSign)
        XCTAssertEqual(status.pseudonymsUsed, 1)

        let signed = try wallet.sign(text: text, today: today, context: nil, lasting: false)
        XCTAssertTrue(signed.checkableByOthers)

        // Another phone, another person.
        let reader = try Wallet.open(store: Memory())
        try reader.connect(issuerUrl: issuer, proofStoreUrl: proofStore, policyJson: policy)
        _ = try reader.signInAsTestIdentity(identity: "dana", today: today)
        let seen = try XCTUnwrap(try reader.check(text: signed.text, today: today, expectedContext: nil).first)
        XCTAssertEqual(seen.status, "verified")
        let theirs = try reader.sign(text: text, today: today, context: nil, lasting: false)
        XCTAssertNotEqual(try reader.check(text: theirs.text, today: today, expectedContext: nil).first?.tag, seen.tag)

        try wallet.withdraw(marker: signed.marker)
        XCTAssertEqual(try reader.check(text: signed.text, today: today, expectedContext: nil).first?.reason, "proof_withdrawn")

        // Nothing listens here: the call fails as unreachable and nothing is signed.
        let lost = try Wallet.open(store: Memory())
        try lost.connect(issuerUrl: "http://127.0.0.1:9", proofStoreUrl: "http://127.0.0.1:9", policyJson: policy)
        XCTAssertThrowsError(try lost.signInAsTestIdentity(identity: "anna", today: today)) { error in
            guard case CivicProofError.Unreachable = error else { return XCTFail("expected unreachable, got \(error)") }
        }
    }
}
