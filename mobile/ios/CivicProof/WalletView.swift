import CivicProofCore
import CivicProofKit
import SwiftUI
import UIKit

/// The credential, the messages signed with it, and where the credential comes from.
struct WalletView: View {
    @Environment(WalletModel.self) private var model
    @State private var issuerAddress = ""
    @State private var proofStoreAddress = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                NeedsCredential()
                if let status = model.status {
                    if status.enrolled {
                        credential(status)
                    }
                    history
                    source(status)
                }
            }
            .padding()
        }
    }

    @ViewBuilder
    private func credential(_ status: WalletStatus) -> some View {
        CardBox {
            Text(status.claimLabel ?? "Credential").font(.headline)
            if let issuer = status.issuerName {
                Text("From: \(issuer)")
            }
            Text("Valid \(status.validFrom ?? "") to \(status.validUntil ?? "")")
            if status.demo {
                Text("A new one is made by itself each month, with the same pseudonym.").font(.footnote)
            } else {
                if let until = status.eligibleUntil {
                    Text("Renews by itself each month until \(until). Then you sign in again.").font(.footnote)
                }
                if let used = status.pseudonymsUsed, let allowed = status.pseudonymsMax {
                    Text("Pseudonym \(used) of the \(allowed) allowed this year.").font(.footnote)
                }
                if status.changeRequested {
                    Text("A new pseudonym has been asked for. It starts with a later credential.").font(.footnote)
                }
            }
        }
        if status.demo {
            Button("Get a new demo credential (new pseudonym)") {
                Task { await model.enrollDemo() }
            }
            .buttonStyle(.bordered)
            .disabled(model.busy)
        } else {
            Button("Ask for a new pseudonym") {
                Task { await model.requestNewPseudonym() }
            }
            .buttonStyle(.bordered)
            .disabled(model.busy || status.changeRequested)
        }
    }

    @ViewBuilder
    private var history: some View {
        Text("Messages you signed").font(.title3.bold())
        if model.history.isEmpty {
            Text("None yet.").foregroundStyle(.secondary)
        }
        ForEach(model.history, id: \.marker) { entry in
            CardBox {
                Text(entry.preview)
                Text("Signed on \(entry.signedOn)")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                if model.status?.demo == true {
                    // The proof of an earlier message, to send to someone who already has the message.
                    Button("Copy its proof") {
                        if let proof = model.proofToSend(entry.marker) {
                            UIPasteboard.general.string = proof
                        }
                    }
                }
                Button("Withdraw the proof") {
                    Task { await model.withdraw(entry.marker) }
                }
                .disabled(model.busy)
            }
        }
    }

    @ViewBuilder
    private func source(_ status: WalletStatus) -> some View {
        Text("Where the credential comes from").font(.title3.bold())
        if status.demo {
            Text("The built-in demo. A stand-in issuer inside this app hands out demo credentials, and proofs stay on this phone unless you send one along with its message. Another phone with this app can then check it. To sign messages that anyone can check from the code alone, connect to an issuer and a proof store.")
                .font(.footnote)
            TextField("Issuer address", text: $issuerAddress)
                .textFieldStyle(.roundedBorder)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            TextField("Proof store address", text: $proofStoreAddress)
                .textFieldStyle(.roundedBorder)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Text("Connecting replaces what this wallet holds. It trusts the demo issuer and proof store of this project.")
                .font(.footnote)
            Button("Connect") {
                Task { await model.connect(issuerUrl: issuerAddress, proofStoreUrl: proofStoreAddress) }
            }
            .buttonStyle(.bordered)
            .disabled(issuerAddress.isEmpty || proofStoreAddress.isEmpty || model.busy)
        } else {
            Text("Issuer: \(status.issuerUrl ?? "")\nProof store: \(status.proofStoreUrl ?? "")")
                .font(.footnote)
            if status.enrolled {
                SignInButton(title: "Sign in again")
                    .buttonStyle(.bordered)
            }
            Button("Back to the built-in demo") {
                Task { await model.useDemo() }
            }
            .buttonStyle(.bordered)
            .disabled(model.busy)
        }
    }
}
