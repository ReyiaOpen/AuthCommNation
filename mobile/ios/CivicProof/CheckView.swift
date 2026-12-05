import CivicProofKit
import SwiftUI
import UIKit

/// Paste a message with its code and see what the proof behind it says.
struct CheckView: View {
    @Environment(WalletModel.self) private var model
    @State private var text = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("A message with its code").font(.headline)
                MessageEditor(text: $text)
                    .onChange(of: text) { model.clearChecked() }
                HStack {
                    Button("Check") {
                        Task { await model.check(text) }
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.busy)
                    Button("Paste") {
                        text = UIPasteboard.general.string ?? ""
                    }
                    .buttonStyle(.bordered)
                }
                Text("A message from another phone in the built-in demo can be checked if its proof came with it.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)

                if let results = model.checked {
                    if results.isEmpty {
                        Notice(
                            text: "No code was found. This message is not signed. That says nothing about whether it is true.",
                            background: Palette.paleAmber,
                            foreground: Palette.amber
                        )
                    }
                    ForEach(Array(results.enumerated()), id: \.offset) { _, checked in
                        ResultCard(checked: checked)
                    }
                }
            }
            .padding()
        }
    }
}
