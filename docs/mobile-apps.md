# Phone apps: signing and vectors on the device

**State, December 2026.** There is an Android app and an iPhone app. Both are
screens on top of one shared wallet, which is tested. Both build. The Android
app has been run once, on an emulated phone. The iPhone app has never been
started. Neither has been on a real phone, and nobody has reviewed them. They
are part of a research prototype, and nothing in them is connected to MitID.

## In short

* An app for Android and one for iPhone, for people who do not use the browser
  extension. Both **sign messages and compute comment vectors on the phone
  itself**. The text does not have to leave the device for either.
* **One shared wallet does the work for both.** Getting a credential, renewing
  it, signing, storing the proof and checking a message are written once, in
  the same core the browser extension uses. The apps add screens and safe
  storage, in Kotlin on Android and in Swift on iPhone.
* The apps work with any other app, without that app's help.
* **They can be tried without any server.** A built-in demo hands out demo
  credentials inside the app. Another phone with the app can check what it
  signs, if the message is sent together with its proof.

## What it looks like

<p>
<img src="images/android/approve.png" width="30%" alt="The Android app asks: Sign exactly this text? It shows the text, and the buttons Cancel and Approve and sign">
<img src="images/android/signed.png" width="30%" alt="The Android app shows the signed message with its code, the buttons Copy and Share, and for the demo the buttons Copy with proof and Share with proof">
<img src="images/android/verified.png" width="30%" alt="Another phone shows the message, which arrived with its proof, as Verified, marked DEMO, with the issuer, the day and the tag">
</p>

These are the Android app's real screens, drawn on a computer by the test that
taps through them. They are not photographs of a phone.

## What the apps do

| | Android | iPhone |
|---|---|---|
| Write a message, see the exact text, approve, get it back with its code | Yes | Yes |
| Copy or share the signed message into any app | Yes | Yes |
| Check a pasted message | Yes | Yes |
| In the demo: send a message together with its proof, and check one that arrived that way from another phone | Yes | Yes |
| Check a post shared from another app | Yes | Not yet |
| "Sign with Civic Proof" in the menu on selected text in other apps | Yes | Not possible in the same way. See below |
| See the credential, the signed messages, and withdraw a proof | Yes | Yes |
| Built-in demo, with no server | Yes | Yes |
| Connect to an issuer and a proof store, and sign in there | Yes | Yes |
| Show the vector the phone made for the text | Yes | Yes |
| Keep the wallet encrypted on this device only, out of backups | Android Keystore | Keychain |
| Ask for a fingerprint or face before each signature | Not yet | Not yet |
| Renew the credential while the app is closed | Not yet. It renews when the app is opened | Not yet. The same |
| A keyboard with a Sign button | Not built | Not built |
| Contribute a record to a research database | Not built | Not built |

## Why one shared wallet

The signing is cryptography that nobody has reviewed yet. Writing it and the
rules around it a second and third time, in Kotlin and in Swift, would mean
three unreviewed versions that have to agree bit for bit. So it is written once,
in Rust, and compiled for each platform:

| Where | How the core gets there |
|---|---|
| Browser extension | Compiled to WebAssembly |
| Command-line tool, issuer, proof store | Used directly |
| Android app | Compiled to a library for each kind of phone processor, called from generated Kotlin |
| iPhone app | Compiled to a framework, called from generated Swift |

The Kotlin and Swift that call the core are written by a tool
([UniFFI](https://mozilla.github.io/uniffi-rs/)), not by hand. The vector method
lives in the same core, so a phone, a browser and a server get the same numbers
from the same text.

What is written by hand in each app is small: the screens, the storage of the
wallet, and a thin model between them. On Android the app's own code is Kotlin.

## Two ways a wallet works

**The built-in demo** is what a new installation starts in. A stand-in issuer
inside the app hands out demo credentials, and the sealed proofs stay on the
phone. The stand-in issuer's key is published in the source code, so anyone can
make its credentials: every result is marked DEMO, and no other software
accepts them.

The demo has no proof store, so the code alone tells another phone nothing. To
show a signed message to someone else, **send it together with its proof**: the
app offers "Copy with proof" and "Share with proof". The proof is one long line
of letters after the message, about 1,500 characters, so it suits a chat or a
mail and not a short post. Any phone with the app in the built-in demo, even one
that has never made a credential, then checks the message like any other:
against the text, and against the demo issuer's key. A proof fits one message
only, and it does not make an altered text pass.

**Connected** to an issuer and a proof store somewhere, the wallet talks to them
exactly as the browser extension and the command-line tool do. What it signs can
then be checked by anyone, with any of the clients. A person signs in on the
issuer's page in the phone's browser and is sent back to the app.

Today a connected wallet trusts the demo issuer and proof store of this project,
whose keys are also public. A real deployment would ship the app with the real
issuer's keys.

## Getting the code into another app

1. **The app's own writing screen.** Write, sign, copy or share the signed text
   into any app. It always works, because it depends on nothing else. Built on
   both.
2. **The menu on selected text (Android).** Select text in any app, choose
   "Sign with Civic Proof", approve, and the selection is replaced by the signed
   text. Where the other app does not allow that, the signed text is copied.
   "Check with Civic Proof" is in the same menu. Built.
3. **The share button.** Share a post from another app to Civic Proof to check
   it. Built on Android. On iPhone this needs a share extension, which is not
   written yet.
4. **A keyboard with a Sign button.** The most convenient, and the most
   limited. On iPhone a keyboard cannot reliably read the whole draft, needs the
   person to grant it network access, and is switched off by the system in
   password fields and by some apps. It should come last, and never be the only
   way. Not built.

None of these needs anything from the app the text ends up in.

## Vectors on the device

Computing the vector on the phone means a person could contribute a record to a
[shared research database](research-database.md) without their text passing
through anyone else. Today the apps only compute the vector and show that they
did. They send it nowhere.

Two rules come first ([protocol, section 12](../spec/protocol.md)):

* **Only what the person signs.** The app computes a vector for a message its
  owner chose to sign and post, and for nothing else. Not private messages, and
  not what is typed on a keyboard. An app that examined everything a person
  writes would be a scanner, whatever it was built for.
* **Nothing leaves without a choice.** The vector stays on the phone unless the
  person has switched contribution on, and it never goes to the proof store.

Three things limit what contributing would be worth:

* **Only people who sign have the app.** Unsigned accounts, where floods come
  from, are not covered. That side still needs a platform, a bot or an outside
  observer.
* **A device can lie.** A vector made by the sender could be chosen to avoid
  being grouped. For a public post anyone can recompute it. For text that is
  not shared, nobody can check. What a device cannot do is look like many
  people: a record comes with the proof for its message, and a person has one
  tag a day.
* **Sending it is a new contact.** Whoever receives the record sees the phone's
  network address at about the time of posting. Contributing has to be a
  choice, off by default, and sent with a delay and through a relay.

## What a phone protects, and what it does not

* **The wallet is encrypted on the device.** On Android under a key that the
  Keystore holds and does not hand out. On iPhone in the Keychain, readable only
  while the phone is unlocked. It is left out of backups, so a new phone means a
  new sign-in.
* **Any code running as the app can use it.** Neither app asks for a
  fingerprint, a face or the passcode before signing yet. The approval screen is
  the only step between a tap and a signature.
* **A copied credential stops working at the end of its month**
  ([threat model, A1](../spec/threat-model.md)).
* **The return from a sign-in can be claimed by another app.** A phone lets any
  app register the address the issuer sends the person back to. The code that
  comes back is useless without a secret that only the wallet that started the
  sign-in holds.
* **A connected wallet's secure connections do not use the phone's own list of
  trusted authorities.** The core carries its own list. A company or school
  that inspects traffic on its phones would break the connection, not read it.
* **The list of signed messages is kept in the wallet,** with the first words of
  each. Someone who opens the unlocked app can read it.
* **A proof that was sent along cannot be taken back.** Withdrawing removes the
  phone's own copy. Whoever received the message with its proof can go on
  checking it.

## Building the apps

| Step | Command | Needs |
|---|---|---|
| Write the Kotlin and Swift that call the core | `scripts/build-mobile-bindings.sh` | Rust |
| Test the wallet from Kotlin and Swift, against a real issuer and proof store | `scripts/test-mobile-bindings.sh` | Gradle, and a Swift toolchain for the Swift part |
| Build the Android app | `scripts/build-android.sh` | The Android SDK and NDK, Rust's Android targets, `cargo-ndk` |
| Build the iPhone app for the simulator | `scripts/build-ios.sh` | A Mac with Xcode, Rust's iPhone targets, XcodeGen |

The Android app comes out as
`mobile/android/app/build/outputs/apk/debug/app-debug.apk`, which can be
installed on a phone that allows it. The iPhone script writes an Xcode project,
`mobile/ios/CivicProof.xcodeproj`, to open and run on a phone.

Two GitHub workflows do the same on GitHub's machines. **Phone apps** runs the
tests and builds both apps whenever their code changes, and needs no secret. It
passes, and it keeps the built Android app as a download on each run.
**iPhone app to TestFlight** signs the iPhone app and uploads it. It is started
by hand, needs an Apple developer account's keys as repository secrets, and has
never been run.

## What has been checked, and how

| | State |
|---|---|
| The shared wallet | Tested in Rust: the built-in demo, a month change, a restart, withdrawal, and a run against the real issuer and proof store in which the command-line tool checks the phone's message and the phone checks the tool's |
| A demo message sent with its proof | Tested: a second wallet that never enrolled verifies it, refuses an altered text, and gets nothing from a proof that belongs to another message, is damaged, or is missing. A long line broken by a mail program still works. A connected wallet ignores such proofs |
| The same wallet from Kotlin | Tested on a computer's JVM, on Linux and on a Mac, with the storage written in Kotlin |
| The same wallet from Swift | Tested on Linux and on a Mac, with the storage written in Swift |
| The Android app's model | Tested on a computer. This is the app without its screens |
| The Android app's screens | Drawn and tapped on a computer by tests: get a credential, write, approve, sign, check, see an altered text refused, check a message from another phone with and without its proof, and sign text selected in another app. No phone or emulator is involved |
| The iPhone app's model | Tested on Linux and on a Mac. The same |
| The shared core compiled for Android phones | Done, for three kinds of processor |
| The Android app | Built into an installable file, and checked by Android's lint |
| The Android app on an emulated phone | Run once, by hand, before proofs could be sent along, on an emulated Android 14 phone: it started, got a demo credential, signed a message, checked it as verified, still had its wallet after being stopped and started again, refused an altered post shared from outside, and signed text sent from the text menu. No crash was logged. The emulator had no hardware acceleration and was very slow, typing was cut short, and no picture of its screen could be taken: the screen was read as text. This is not a test in this repository |
| The shared core compiled for iPhone | Done on GitHub's Mac, for phones and for the simulator |
| The iPhone app | Compiled and built for the simulator on GitHub's Mac, with Xcode 26.6 and no warnings from its code. **Never started**: no test opens it, and its screens and Keychain storage have never run |
| Either app on a real phone | Not done |
| The sign-in from a phone, in a real browser | Not done. The same steps are tested without a browser |
| The TestFlight workflow | Never run |

## Not built

* A fingerprint, face or passcode check before signing.
* Renewal while the app is closed.
* A share extension on iPhone, so that a post can be shared to the app.
* Messages bound to one platform, and lasting tags, in the screens. The wallet
  underneath supports both.
* Keyboards.
* Contributing a record to a research database.
* Languages other than English.
* Anything about MitID. The open question about its terms is the same as for
  the browser extension ([MitID assessment](mitid-integration.md)).
