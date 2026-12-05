import CivicProofKit
import SwiftUI

struct ContentView: View {
    @Environment(WalletModel.self) private var model
    @State private var tab = Tab.write

    enum Tab: Hashable {
        case write, check, wallet
    }

    var body: some View {
        VStack(spacing: 0) {
            Text("Research prototype. Nothing here is connected to MitID or any real identity.")
                .font(.footnote)
                .foregroundStyle(Palette.amber)
                .padding(.horizontal)
                .padding(.vertical, 6)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Palette.paleAmber)
            if let error = model.error {
                HStack(alignment: .top) {
                    Text(error).foregroundStyle(Palette.red)
                    Spacer()
                    Button("Dismiss") { model.dismissError() }
                }
                .padding(12)
                .background(Palette.paleRed)
            }
            if model.unreadable {
                Unreadable()
            } else {
                TabView(selection: $tab) {
                    WriteView(openWallet: { tab = .wallet })
                        .tabItem { Label("Write", systemImage: "square.and.pencil") }
                        .tag(Tab.write)
                    CheckView()
                        .tabItem { Label("Check", systemImage: "checkmark.seal") }
                        .tag(Tab.check)
                    WalletView()
                        .tabItem { Label("Wallet", systemImage: "person.crop.circle.badge.checkmark") }
                        .tag(Tab.wallet)
                }
            }
        }
        .overlay(alignment: .top) {
            if model.busy {
                ProgressView()
                    .padding(8)
                    .background(.thinMaterial, in: Capsule())
                    .padding(.top, 36)
            }
        }
        .tint(Palette.green)
        .task { await model.open() }
    }
}

/// Shown when the saved wallet cannot be read. Nothing is deleted until the person asks.
private struct Unreadable: View {
    @Environment(WalletModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Notice(
                text: "The wallet saved on this phone cannot be read. Starting over deletes it. You then get a new credential, under a new pseudonym.",
                background: Palette.paleRed,
                foreground: Palette.red
            )
            Button("Start over") {
                Task { await model.startOver { KeychainStore().erase() } }
            }
            .buttonStyle(.borderedProminent)
            Spacer()
        }
        .padding()
    }
}
