import CivicProofCore
import Foundation
import XCTest

/// Calls the shared core from Swift, through the generated bindings, the way an
/// iPhone app would. The issuer is a stand-in program; nothing here uses a network.
final class BindingsTests: XCTestCase {
    private let text = "I think Denmark needs a broader discussion about digital sovereignty."
    private let today = "2026-12-05"

    private func object(_ json: String) throws -> [String: Any] {
        try XCTUnwrap(JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
    }

    private func json(_ value: Any?) throws -> String {
        String(decoding: try JSONSerialization.data(withJSONObject: try XCTUnwrap(value)), as: UTF8.self)
    }

    /// Sends an enrollment request to the stand-in issuer and returns `{ response, policy }`.
    private func askIssuer(_ request: String) throws -> [String: Any] {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["CIVIC_PROOF_ISSUER"], "set CIVIC_PROOF_ISSUER to the stand-in issuer")
        let process = Process()
        process.executableURL = URL(fileURLWithPath: path)
        let input = Pipe()
        let output = Pipe()
        process.standardInput = input
        process.standardOutput = output
        try process.run()
        input.fileHandleForWriting.write(Data(request.utf8))
        try input.fileHandleForWriting.close()
        let answer = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        XCTAssertEqual(process.terminationStatus, 0, "the stand-in issuer failed")
        return try object(String(decoding: answer, as: UTF8.self))
    }

    /// Gets a credential the way an app does: begin on the device, ask the issuer, finish on the device.
    private func enroll() throws -> (credential: String, policy: String) {
        let begun = try object(try beginEnrollment())
        let answer = try askIssuer(try json(begun["request"]))
        let policy = try json(answer["policy"])
        let credential = try finishEnrollment(stateJson: try json(begun["state"]), responseJson: try json(answer["response"]), policyJson: policy)
        return (credential, policy)
    }

    private func check(_ content: String, _ marker: String, _ sealed: String, _ policy: String) throws -> [String: Any] {
        try object(try verify(content: content, marker: marker, source: "found", sealed: sealed, policyJson: policy, today: today, storedOn: nil, expectedContext: nil))
    }

    func testAMessageIsSignedAndCheckedFromSwift() throws {
        let (credential, policy) = try enroll()

        let signed = try object(try sign(text: text, credentialJson: credential, policyJson: policy, today: today, context: nil, lasting: false))
        let marker = try XCTUnwrap(signed["marker"] as? String)
        let sealed = try XCTUnwrap(signed["sealed"] as? String)
        XCTAssertTrue(marker.hasPrefix("[cp1:DK:"))
        XCTAssertEqual(signed["canonical_text"] as? String, canonicalize(text: text))
        XCTAssertTrue(signedSegments(text: "\(text) \(marker)").contains(try XCTUnwrap(signed["lookup_id"] as? String)))

        XCTAssertEqual(try check(text, marker, sealed, policy)["status"] as? String, "verified")
        XCTAssertEqual(try check(text.replacingOccurrences(of: "broader", with: "narrower"), marker, sealed, policy)["reason"] as? String, "content_mismatch")
        let gone = try object(try verify(content: text, marker: marker, source: "unreachable", sealed: nil, policyJson: policy, today: today, storedOn: nil, expectedContext: nil))
        XCTAssertEqual(gone["status"] as? String, "unavailable")
    }

    func testAMessageBoundToOnePlatformKeepsItsTagThere() throws {
        let (credential, policy) = try enroll()
        func tag(_ context: String) throws -> String {
            let signed = try object(try sign(text: text, credentialJson: credential, policyJson: policy, today: today, context: context, lasting: true))
            return try XCTUnwrap((signed["proof"] as? [String: Any])?["nym"] as? String)
        }
        XCTAssertEqual(try tag("meet.example"), try tag("meet.example"))
        XCTAssertNotEqual(try tag("meet.example"), try tag("other.example"))
    }

    func testTheVectorMadeInSwiftIsTheOneEveryOtherImplementationMakes() {
        XCTAssertEqual(vectorMethod(), "civic-proof/lexical-256/v1")
        let library = "I strongly oppose the plan to close the local library."
        XCTAssertEqual(commentFingerprint(text: library), "84ef29158501c0f0")
        let vector = commentVector(text: library)
        XCTAssertEqual(vector.count, 256)
        let start = Data(vector.prefix(33).map { UInt8(bitPattern: $0) }).base64EncodedString()
        XCTAssertEqual(start, "FgAAAAAAAAAAAAAAABYAAPAAAOrqAAAAAAAAAAAQAAAA")
        XCTAssertEqual(commentFingerprint(text: "Rødgrød med fløde på rådhuset."), "08c57f7d13c83b19")

        let a = commentVector(text: "I strongly oppose the plan to close the local library. It serves our children and our elderly.")
        let b = commentVector(text: "I firmly oppose the proposal to close the local library. It serves our kids and our elderly.")
        let c = commentVector(text: "The new bicycle lanes on Havnegade are a great improvement for commuters.")
        XCTAssertGreaterThan(vectorSimilarity(a: a, b: b), 0.65)
        XCTAssertLessThan(vectorSimilarity(a: a, b: c), 0.25)
    }

    func testAMistakeReachesSwiftAsAnErrorWithAReason() throws {
        let (credential, policy) = try enroll()
        XCTAssertThrowsError(try sign(text: text, credentialJson: credential, policyJson: policy, today: "2027-01-05", context: nil, lasting: false)) { error in
            XCTAssertTrue(error is CivicProofError)
            XCTAssertFalse(error.localizedDescription.isEmpty)
        }
        XCTAssertThrowsError(try sign(text: text, credentialJson: "{}", policyJson: policy, today: today, context: nil, lasting: false))
        XCTAssertThrowsError(try sign(text: text, credentialJson: credential, policyJson: policy, today: today, context: nil, lasting: true))
    }
}
