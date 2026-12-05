import CivicProofCore
import CivicProofKit
import SwiftUI
import UIKit

/// Write a message, approve its exact text, and get it back with its code.
struct WriteView: View {
    @Environment(WalletModel.self) private var model
    @State private var draft = ""
    @State private var approving: SignPreview?

    private var hasText: Bool {
        !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                NeedsCredential()
                Text("Your message").font(.headline)
                MessageEditor(text: $draft)
                    .onChange(of: draft) { model.clearSigned() }
                Button("Sign…") {
                    approving = model.preview(draft)
                }
                .buttonStyle(.borderedProminent)
                .disabled(!hasText || model.status?.canSign != true || model.busy)

                if let signed = model.signed {
                    CardBox(background: Palette.paleGreen) {
                        Text("Signed. Post the text with its code:")
                            .font(.headline)
                            .foregroundStyle(Palette.green)
                        Text(signed.text)
                            .textSelection(.enabled)
                        HStack {
                            Button("Copy") { UIPasteboard.general.string = signed.text }
                                .buttonStyle(.borderedProminent)
                            ShareLink(item: signed.text) { Text("Share") }
                                .buttonStyle(.bordered)
                        }
                        if let withProof = signed.textWithProof {
                            Text("Built-in demo: there is no proof store, so the code alone cannot be checked by anyone else. To let another phone with this app check the message, send it together with its proof. The proof is a long line of letters, about 1,500 characters.")
                                .font(.footnote)
                            HStack {
                                Button("Copy with proof") { UIPasteboard.general.string = withProof }
                                    .buttonStyle(.bordered)
                                ShareLink(item: withProof) { Text("Share with proof") }
                                    .buttonStyle(.bordered)
                            }
                        }
                    }
                }

                if hasText {
                    let summary = model.vectorSummary(draft)
                    Text("Worked out on this phone: \(summary.numbers) numbers that describe the wording (fingerprint \(summary.fingerprint)). They stay here and are sent nowhere.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
            .padding()
        }
        .sheet(isPresented: Binding(get: { approving != nil }, set: { shown in if !shown { approving = nil } })) {
            if let preview = approving {
                ApproveSheet(
                    preview: preview,
                    approve: {
                        approving = nil
                        Task { await model.sign(draft) }
                    },
                    cancel: { approving = nil }
                )
            }
        }
    }
}
