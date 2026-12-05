import AuthenticationServices
import CivicProofCore
import CivicProofKit
import SwiftUI

enum Palette {
    static let green = Color(red: 0x0B / 255, green: 0x6B / 255, blue: 0x47 / 255)
    static let red = Color(red: 0xA3 / 255, green: 0x20 / 255, blue: 0x20 / 255)
    static let amber = Color(red: 0x76 / 255, green: 0x56 / 255, blue: 0x00 / 255)
    static let paleGreen = Color(red: 0xD9 / 255, green: 0xEF / 255, blue: 0xE4 / 255)
    static let paleRed = Color(red: 0xF6 / 255, green: 0xDA / 255, blue: 0xDA / 255)
    static let paleAmber = Color(red: 0xF6 / 255, green: 0xEB / 255, blue: 0xC6 / 255)
    static let paleGrey = Color(red: 0xF3 / 255, green: 0xF6 / 255, blue: 0xF5 / 255)
}

/// A coloured box with a message.
struct Notice: View {
    let text: String
    let background: Color
    let foreground: Color

    var body: some View {
        Text(text)
            .foregroundStyle(foreground)
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(background, in: RoundedRectangle(cornerRadius: 12))
    }
}

/// A plain card around some content.
struct CardBox<Content: View>: View {
    var background: Color = Palette.paleGrey
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            content
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(background, in: RoundedRectangle(cornerRadius: 12))
    }
}

/// A multi-line text field with a border.
struct MessageEditor: View {
    @Binding var text: String

    var body: some View {
        // A message that comes with its proof is long. The box scrolls instead of pushing the result away.
        TextEditor(text: $text)
            .frame(height: 180)
            .padding(6)
            .overlay(RoundedRectangle(cornerRadius: 8).stroke(Color.secondary.opacity(0.4)))
    }
}

/// Opens the issuer's sign-in page in the system's sign-in sheet and hands the answer to the wallet.
struct SignInButton: View {
    @Environment(WalletModel.self) private var model
    @Environment(\.webAuthenticationSession) private var webAuthenticationSession
    let title: String

    var body: some View {
        Button(title) {
            Task {
                guard let address = await model.beginSignIn() else { return }
                do {
                    let back = try await webAuthenticationSession.authenticate(using: address, callbackURLScheme: "civicproof")
                    await model.finishSignIn(returnUrl: back.absoluteString)
                } catch {
                    // The person closed the sheet. Nothing was issued.
                }
            }
        }
        .disabled(model.busy)
    }
}

/// Shown wherever a credential is needed and there is none.
struct NeedsCredential: View {
    @Environment(WalletModel.self) private var model

    private var reason: String? {
        guard let status = model.status else { return nil }
        if !status.enrolled {
            return "You need a credential before you can sign."
        }
        if status.needsSignIn {
            return "Your credential has run out. Sign in again to carry on under the same pseudonym."
        }
        if let starts = status.startsOn {
            return "Your new pseudonym starts on \(starts). Until then this wallet cannot sign."
        }
        return nil
    }

    var body: some View {
        if let reason, let status = model.status {
            CardBox {
                Text(reason)
                if status.startsOn == nil {
                    if status.demo {
                        Text("The built-in demo gives you one without any sign-in. It proves nothing about you.")
                            .font(.footnote)
                        Button("Get a demo credential") {
                            Task { await model.enrollDemo() }
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(model.busy)
                    } else {
                        SignInButton(title: "Sign in at the issuer")
                            .buttonStyle(.borderedProminent)
                    }
                }
            }
        }
    }
}

/// Asks for approval of the exact text. Nothing is signed before this is confirmed.
struct ApproveSheet: View {
    let preview: SignPreview
    let approve: () -> Void
    let cancel: () -> Void

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(preview.canonicalText)
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Palette.paleGrey, in: RoundedRectangle(cornerRadius: 8))
                    ForEach(preview.warnings, id: \.self) { warning in
                        Text("Warning: \(warning)")
                            .font(.footnote)
                            .foregroundStyle(Palette.red)
                    }
                    Text("Your signature says that a registered person approved this text. It does not say who you are.")
                        .font(.footnote)
                    Button("Approve and sign", action: approve)
                        .buttonStyle(.borderedProminent)
                }
                .padding()
            }
            .navigationTitle("Sign exactly this text?")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", action: cancel)
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}

/// The result of checking one signed part of a text.
struct ResultCard: View {
    let checked: Checked

    private var colours: (background: Color, foreground: Color) {
        switch checked.status {
        case "verified": return (Palette.paleGreen, Palette.green)
        case "invalid", "revoked": return (Palette.paleRed, Palette.red)
        default: return (Palette.paleAmber, Palette.amber)
        }
    }

    var body: some View {
        CardBox(background: colours.background) {
            HStack(spacing: 8) {
                Text(checked.headline)
                    .font(.headline)
                    .foregroundStyle(colours.foreground)
                if checked.demo {
                    Text("DEMO")
                        .font(.caption2.bold())
                        .foregroundStyle(.white)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Palette.amber, in: RoundedRectangle(cornerRadius: 4))
                }
            }
            Text(checked.detail)
            if let issuer = checked.issuerName {
                Text("Issuer: \(issuer)").font(.footnote)
            }
            if let day = checked.signedOn {
                Text("Signed on \(day)").font(.footnote)
            }
            if let tag = checked.tag {
                Text("\(checked.lastingTag ? "Tag on this platform" : "Tag for that day"): \(String(tag.prefix(12)))…")
                    .font(.footnote.monospaced())
            }
            Text(checked.content)
                .font(.footnote)
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.white.opacity(0.6), in: RoundedRectangle(cornerRadius: 6))
        }
    }
}
