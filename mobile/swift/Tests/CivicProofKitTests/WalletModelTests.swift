import CivicProofCore
import CivicProofKit
import Foundation
import XCTest

/// The app's model, run on a computer against the shared core. The screens only
/// call these functions and show the properties, so this is the app without its screens.
@MainActor
final class WalletModelTests: XCTestCase {
    private let text = "I think Denmark needs a broader discussion about digital sovereignty."

    private final class Memory: SecretStore, @unchecked Sendable {
        private let lock = NSLock()
        private var value: String?

        init(_ value: String? = nil) {
            self.value = value
        }

        var saved: String? {
            lock.lock()
            defer { lock.unlock() }
            return value
        }

        func load() -> String? {
            saved
        }

        func save(wallet: String) {
            lock.lock()
            defer { lock.unlock() }
            value = wallet
        }

        func erase() {
            lock.lock()
            defer { lock.unlock() }
            value = nil
        }
    }

    private func model(_ store: SecretStore, today: String = "2026-12-05") -> WalletModel {
        WalletModel(store: store, policy: { "{}" }, today: { today })
    }

    func testAPersonGetsADemoCredentialSignsAMessageAndChecksIt() async throws {
        let model = model(Memory())
        await model.open()
        XCTAssertEqual(model.status?.enrolled, false)

        await model.sign(text)
        XCTAssertNotNil(model.error, "signing without a credential says why it did not work")
        XCTAssertNil(model.signed)

        await model.enrollDemo()
        XCTAssertNil(model.error)
        XCTAssertEqual(model.status?.canSign, true)

        XCTAssertEqual(model.preview("  \(text) ")?.canonicalText, text)
        await model.sign(text)
        let signed = try XCTUnwrap(model.signed)
        XCTAssertTrue(signed.text.hasPrefix(text) && signed.text.hasSuffix(signed.marker))
        XCTAssertEqual(model.history.count, 1)
        XCTAssertFalse(model.busy)

        await model.check(signed.text)
        XCTAssertEqual(model.checked?.first?.status, "verified")
        await model.check(signed.text.replacingOccurrences(of: "broader", with: "narrower"))
        XCTAssertEqual(model.checked?.first?.status, "invalid")
        await model.check("A message nobody signed.")
        XCTAssertEqual(model.checked, [])

        // Another phone, where the app was just installed, checks the message when its proof came along.
        let otherPhone = self.model(Memory())
        await otherPhone.check(try XCTUnwrap(signed.textWithProof))
        XCTAssertEqual(otherPhone.checked?.first?.status, "verified")
        XCTAssertEqual(otherPhone.checked?.first?.proofCameWithMessage, true)
        await otherPhone.check(signed.text)
        XCTAssertEqual(otherPhone.checked?.first?.status, "unavailable")
        XCTAssertEqual(model.proofToSend(signed.marker).map { signed.text + "\n" + $0 }, signed.textWithProof)

        await model.withdraw(signed.marker)
        XCTAssertTrue(model.history.isEmpty)
    }

    func testTheWalletIsStillThereWhenTheAppIsOpenedAgain() async {
        let store = Memory()
        let first = model(store)
        await first.open()
        await first.enrollDemo()
        await first.sign(text)

        let later = model(store, today: "2027-01-10")
        await later.open()
        XCTAssertEqual(later.status?.canSign, true)
        XCTAssertEqual(later.status?.validUntil, "2027-01-31", "opening the app in a new month fetched the new credential")
        XCTAssertEqual(later.history.count, 1)
    }

    func testAWalletThatCannotBeReadIsNotReplacedByAnEmptyOneWithoutAsking() async {
        let store = Memory("unreadable")
        let model = model(store)
        await model.open()
        XCTAssertTrue(model.unreadable)
        XCTAssertEqual(store.saved, "unreadable", "nothing was overwritten")

        await model.startOver { store.erase() }
        XCTAssertFalse(model.unreadable)
        XCTAssertEqual(model.status?.enrolled, false)
    }

    func testThePhoneWorksOutAVectorForATextByItself() {
        let summary = model(Memory()).vectorSummary("I strongly oppose the plan to close the local library.")
        XCTAssertEqual(summary.numbers, 256)
        XCTAssertEqual(summary.fingerprint, "84ef29158501c0f0")
    }
}
