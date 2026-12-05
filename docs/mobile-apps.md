# Phone apps: signing and vectors on the device

**Plan, December 2026.** What exists is the shared core's interface for phones,
and the Swift and Kotlin sources generated from it. The Kotlin sources have been
compiled and run against the core on a computer. The Swift sources have not been
compiled. The apps themselves do not exist, and nothing here has been compiled
for a phone or run on one: that needs a Mac with Xcode for iOS and the Android
SDK for Android, and neither was available where this was written.

## In short

* An iOS app and an Android app, for people who do not use the browser
  extension. Both **sign messages and compute comment vectors on the phone
  itself**. The text does not have to leave the device for either.
* **One shared core does the cryptography for both.** The apps are thin: Swift
  on iOS, Kotlin on Android, each calling the same core that the browser
  extension already uses.
* The apps work with any other app, without that app's help, through the share
  button, a keyboard, or their own writing screen.

## Why one shared core

The signing is cryptography that nobody has reviewed yet. Writing it a second
and third time, in Swift and in Kotlin, would mean three unreviewed versions
that have to agree bit for bit. So it is written once, in Rust, and compiled
for each platform:

| Where | How the core gets there |
|---|---|
| Browser extension | Compiled to WebAssembly |
| Command-line tool, issuer, proof store | Used directly |
| iOS app | Compiled to a static library, called from generated Swift |
| Android app | Compiled to a shared library, called from generated Kotlin |

The vector method lives in the same core, so a phone, a browser and a server
get the same numbers from the same text. Tests pin the same values in the Rust
version, in the JavaScript version, and in Kotlin through the generated
bindings.

If a team would rather write more of the Android app in Swift as well, the
shared core does not stand in the way. The Android features this app needs,
such as the keyboard service and the system key store, are reached through
Kotlin or Java either way.

## What happens on the phone

| Step | How |
|---|---|
| Sign in with MitID, once a year | In the system's sign-in sheet, handing over to the MitID app. The app never sees the MitID password |
| Keep the credential | Encrypted under a key held by the phone's secure hardware, on this device only, left out of backups |
| Renew each month | A background task in the last week of the month. No sign-in |
| Sign a message | The core makes the proof on the phone. The app shows the exact text first and asks for Face ID or a fingerprint |
| Store the sealed proof | One upload to the proof store. This is the only network call at signing |
| Check a message | Share any post to the app, or paste it. The app fetches the proof and checks it on the phone |
| Make the vector | Computed on the phone from the same text. It stays there unless the person chooses to contribute it |

## Getting the code into another app

Three ways, in the order they should be built:

1. **The app's own writing screen.** Write, sign, copy or share the signed text
   into any app. It always works, because it depends on nothing else.
2. **The share button.** Select text in any app, share it to Civic Proof,
   approve, and the signed text comes back on the clipboard. The same route
   checks a post someone else wrote.
3. **A keyboard with a Sign button.** The most convenient, and the most
   limited. On iOS a keyboard cannot reliably read the whole draft, needs the
   person to grant it network access, and is switched off by the system in
   password fields and by some apps. It should come last, and never be the only
   way.

None of these needs anything from the app the text ends up in.

## What the core offers an app

The Swift names are shown. Kotlin has the same functions.

| Function | What it does |
|---|---|
| `canonicalize(text:)` | The exact text a signature will cover, to show before approval |
| `lintText(text:)` | Warnings about invisible or misleading characters |
| `beginEnrollment()`, `finishEnrollment(…)` | The two steps around the issuer's answer when getting a credential |
| `beginMonthlyRenewal(…)`, `renewalProof(…)` | The same for the monthly renewal, keeping the pseudonym |
| `sign(text:…context:lasting:)` | Signs on the device. Returns the code and the sealed proof to upload |
| `signedSegments(text:)` | Finds the codes in a text and what each covers |
| `verify(…)`, `receiptDay(…)` | Checks a text against its proof, including years later |
| `commentVector(text:)`, `commentFingerprint(text:)` | The vector and fingerprint of a comment, made on the device |
| `vectorSimilarity(a:b:)` | How alike two vectors are |

No function touches the network. Talking to the issuer and the proof store is
the app's part, as it is the browser extension's.

## Vectors on the device

Computing the vector on the phone means a person can contribute a record to a
[shared research database](research-database.md) without their text passing
through anyone else.

Two rules come first ([protocol, section 12](../spec/protocol.md)):

* **Only what the person signs.** The app computes a vector for a message its
  owner chose to sign and post, and for nothing else. Not drafts, not private
  messages, not what is typed on a keyboard. An app that examined everything a
  person writes would be a scanner, whatever it was built for.
* **Nothing leaves without a choice.** The vector stays on the phone unless the
  person has switched contribution on, and it never goes to the proof store.

Three things limit what it is worth:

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

## What phone hardware can and cannot protect

The credential is a secret of a kind that phone secure hardware cannot hold
directly, because that hardware supports only a few standard key types. So the
credential is encrypted under a hardware-held key, and unlocked with Face ID or
a fingerprint for each signature. That is much better than the browser
extension's storage, and it is still weaker than a key that never leaves the
hardware: malware running as the app while it is unlocked could copy the
credential. A copied credential stops working at the end of its month
([threat model, A1](../spec/threat-model.md)).

## Building it

Step 1 runs here and is tested. Steps 2 and 3 have not been run.

1. `scripts/build-mobile-bindings.sh` writes the Swift and Kotlin sources into
   `mobile/generated/`. It runs on any machine with Rust.
   `scripts/test-mobile-bindings.sh` then compiles the Kotlin sources and runs
   four tests through them on the computer's JVM (`mobile/kotlin`, needs
   Gradle): a credential is fetched from a stand-in issuer, a message is signed
   and checked, a mistake arrives as an exception, and the vector has the pinned
   values.
2. **iOS**, on a Mac: add the Rust targets for iPhone and the simulator, build
   `civic-proof-mobile` for each, bundle the results as one framework, and add
   it to the app with the generated Swift file.
3. **Android**: with the Android NDK, build `civic-proof-mobile` for the phone
   architectures into the app's native-library folder, and add the generated
   Kotlin file. The generated code calls the core through the JNA library,
   which the app adds in its Android packaging.

## What exists and what does not

| | State |
|---|---|
| The core's interface for phones (`crates/civic-proof-mobile`) | Built. Tests enroll, sign, check and prepare a renewal through it, on a computer |
| The vector method in the shared core | Built. Gives the same values as the JavaScript version |
| Generated Kotlin sources | Compiled, and run against the core on a computer's JVM. Four tests. Never run on Android |
| Generated Swift sources | Written by the same script. Not compiled, because no Swift compiler was available |
| The core compiled for iPhone or Android | Not done |
| The iOS app and the Android app | Not built |
| Sign-in with MitID from a phone | Not built. The same open question about MitID's terms applies ([MitID assessment](mitid-integration.md)) |
| Keyboards | Not built |
| Contributing a record from the phone | Not built |

## Order of work

1. iOS app: wallet, writing screen, share button, checking.
2. The same on Android.
3. Monthly renewal in the background, on both.
4. Keyboards.
5. Opt-in contribution of records.
