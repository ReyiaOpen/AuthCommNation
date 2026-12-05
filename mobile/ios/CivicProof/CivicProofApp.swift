import CivicProofKit
import SwiftUI

/// The trust policy of this project's demo issuer and proof store, for a wallet that connects to them.
private let demoTrustPolicy: String = {
    guard let url = Bundle.main.url(forResource: "demo-trust-policy", withExtension: "json"),
          let text = try? String(contentsOf: url, encoding: .utf8)
    else { return "{}" }
    return text
}()

/// The Civic Proof app for iPhone. The screens are here. Everything they do goes
/// through `WalletModel`, which drives the shared core.
@main
@MainActor
struct CivicProofApp: App {
    @State private var model = WalletModel(store: KeychainStore(), policy: { demoTrustPolicy })

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environment(model)
        }
    }
}
