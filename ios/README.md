# Keyala iOS

External testers: see the [TestFlight tester guide](TestFlight/TESTER_GUIDE.md) in English, Traditional Chinese and Japanese. It accompanies an invitation; it does not establish that a build is available in TestFlight.

Native SwiftUI client, iOS 17 or newer. Fresh installs connect to the built-in production service and start with Sign in with Apple. Existing explicit staging/custom server choices are preserved. No server URL entry is needed for normal use. HTTPS is required; HTTP is accepted only for loopback hosts when the development option is enabled.

The four tabs are **Inbox**, **Apps**, **Keys**, and **Settings**. Inbox has Waiting and Activity lists and a primary scanner action. Scan the app website’s connection QR or tap its link on this phone, review the source, then approve. The KY- code remains a fallback. Camera denial and unsupported devices retain code entry. Settings contains account, appearance, notifications and Developer options. In **Inbox → Activity**, tap a past request to inspect its full payload and any recorded provider response.

The request review sheet puts the requester and estimated cost first, followed by readable messages and expandable exact JSON. “This call only” is the default access. Optional device verification uses Face ID, Touch ID or the device passcode before sending an approval. **Swipe to allow** starts off and requires accepting a warning in Settings. It only permits once-only approval of an already-loaded request with an estimate of $0.05 or less; other rows open review. Estimates are not guaranteed final charges. Full swipe is disabled.

**Keys → Paste from your computer** shows the current server’s `/add-key` setup address with a system Share action. Open it on a computer, choose a provider, scan the setup QR with this phone, check the server/provider and explicitly approve the computer. Paste the key on the computer. The phone waits for submission, shows the candidate’s last four characters, then requires a separate Save action to add a new key. Closing a setup never confirms it; rescan the same unexpired QR to resume. Explicit cancellation discards an owned candidate. The phone never downloads the full key. If setup started while connecting an app, **Continue connecting app** returns to that pairing after saving; a newer pairing or server change supersedes the old one, and Continue rechecks that the pairing is still pending. Recovering a saved enrollment after a lost response reloads key metadata before offering Continue.

Pasting a key directly on this phone remains a fallback: provider-specific format hints, official console links and a system Paste button. Universal Clipboard can transfer a copied key from a Mac. Saving failure keeps the entered key available to retry; leaving the page, switching providers, or changing accounts clears the field. Keys are never encoded in QR codes.

**Keys → Connect OpenRouter** opens the system authentication session with a suggested $10 limit that can be changed on the consent page. This uses the user's OpenRouter account and credits. The backend owns PKCE and stores the key; the phone matches the completion URL to its flow, then reads the owner-authenticated flow status and key metadata before reporting success. Closing the authentication window cancels a still-pending server flow. An exchange already underway keeps its recorded outcome and is never automatically retried. OpenAI and Anthropic retain computer import or direct paste. A live OpenRouter consent/exchange still requires verification with a real account; the full native loop has been checked against the backend's no-spend mock. A successful authorization adds a new named key; it does not replace another key or change existing app bindings. Completion is confirmed by the saved key ID, never by matching its last four characters.

**Keys** is a wallet overview of known costs from requests sent through Keyala. Provider cards lead to keys grouped by project. Each key has its own ID, name, purpose, check result and check time; you can replace its secret without changing its ID, recheck it, or remove it. Pairing chooses the key explicitly when a provider has several. Removing a key stops future sends bound to it; other keys are not selected automatically. The full secret remains write-only.

**Usage** provides 7-day, 30-day and six-month UTC views, daily selection and a table. A missing cost remains unknown; estimates are not added to known costs. These figures are calculated from reported token usage and Keyala’s price table, not provider invoices. Provider usage connections and system widgets are deferred.

**Usage statements** lets you choose the period, scope and apps, preview the selected totals, and generate a required PDF with optional CSV. Statements are available in English, Japanese and Traditional Chinese, and are kept for 90 days. The server freezes the rows and labels; the phone checks downloaded file hashes before preview, sharing or saving. Statements contain no prompts or responses and are not receipts or tax invoices.


## Signing and device services

The release bundle identifier is `app.sorevan.masterkey`. Register it on the paid team with **Sign in with Apple** and **Push Notifications** enabled, and set the same value for `KEYALA_APPLE_BUNDLE_ID` and `KEYALA_APNS_TOPIC` on the server. Xcode development builds use sandbox APNs. TestFlight and App Store builds use production APNs.

For a Personal Team preview, select **Settings → Developer options → Enable developer options → Use sample data** explicitly. Samples are offline and cannot send keys or model calls. This is separate from server mock mode. For a real approval round trip without provider charges, turn samples off and connect to a private backend with `KEYALA_DEV_LOGIN=1`, `KEYALA_VENDOR_MOCK=1`, and fake keys. The phone cannot enable mock mode on a server. Restrict network access to test devices because development login lets anyone claim any email address. Staging and custom server controls are also under Developer options.

### Temporary physical-device build with a Personal Team

Install the matching iOS component from **Xcode → Settings → Components** if Xcode reports it missing. Connect and unlock the iPhone, trust the Mac if prompted, and enable Developer Mode on the phone. Sign in under **Xcode → Settings → Accounts** and use the Personal Team's ID in the build command. Find the build destination and installation device identifiers with:

```sh
xcodebuild -project ios/Keyala/Keyala.xcodeproj -scheme Keyala -showdestinations
xcrun devicectl list devices
```

Build from a temporary copy so the shipping target keeps its paid capabilities. From the repository root:

```sh
preview_dir=$(mktemp -d /private/tmp/keyala-preview.XXXXXXXX)
cp -R ios/Keyala "$preview_dir/Keyala"
preview_project="$preview_dir/Keyala/Keyala.xcodeproj"
plutil -convert xml1 "$preview_project/project.pbxproj"
/usr/libexec/PlistBuddy \
  -c 'Delete :objects:A10000000000000000000001:attributes:TargetAttributes:A10000000000000000000002:SystemCapabilities' \
  -c 'Delete :objects:A10000000000000000000042:buildSettings:CODE_SIGN_ENTITLEMENTS' \
  -c 'Delete :objects:A10000000000000000000043:buildSettings:CODE_SIGN_ENTITLEMENTS' \
  "$preview_project/project.pbxproj"
/usr/libexec/PlistBuddy -c 'Clear dict' "$preview_dir/Keyala/Keyala.entitlements"

xcodebuild -project "$preview_project" \
  -scheme Keyala -configuration Debug \
  -destination 'id=YOUR_XCODE_DESTINATION_ID' \
  -allowProvisioningUpdates -allowProvisioningDeviceRegistration \
  CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=YOUR_TEAM_ID \
  PRODUCT_BUNDLE_IDENTIFIER=app.sorevan.masterkey.preview \
  -derivedDataPath "$preview_dir/build" build
```

The preview uses `app.sorevan.masterkey.preview` and omits the paid-team entitlements. Sign in with Apple and remote push require the paid team. Install with the device ID listed by `devicectl`:

```sh
xcrun devicectl device install app \
  --device YOUR_COREDEVICE_ID \
  "$preview_dir/build/Build/Products/Debug-iphoneos/Keyala.app"
```

Open Keyala on the iPhone. If iOS asks you to trust your developer profile, select your Apple Account under **Settings → General → VPN & Device Management** and follow the prompts.

Personal Team provisioning expires after seven days. Rebuild and reinstall when it expires.

## Build

Release uploads use Xcode 27.2 or later with the iOS 27.2 SDK or later. The app's
minimum supported iOS version remains 17. Set `DEVELOPER_DIR` when multiple Xcode
versions are installed, then confirm `xcodebuild -version` and
`xcrun --sdk iphoneos --show-sdk-version` before archiving. `CURRENT_PROJECT_VERSION`
in the target build settings supplies `CFBundleVersion`; increase it for each
App Store Connect delivery. Validate the full archive, including its assets and
localizations, before uploading.

```sh
xcodebuild -project ios/Keyala/Keyala.xcodeproj \
  -target Keyala -configuration Debug -sdk iphonesimulator \
  CODE_SIGNING_ALLOWED=YES CODE_SIGN_IDENTITY=- \
  CONFIGURATION_BUILD_DIR=/private/tmp/keyala-ios-products \
  OBJROOT=/private/tmp/keyala-ios-obj \
  SYMROOT=/private/tmp/keyala-ios-sym build
```

An ad-hoc signature enables Keychain sessions in the simulator without an Apple
certificate. If Xcode has a newer SDK than the installed simulator runtimes,
the icon compiler may require a matching runtime. For local UI testing without
that download, append `EXCLUDED_SOURCE_FILE_NAMES=Assets.xcassets`; this skips
the icon catalog only. Install a matching runtime to validate the full icon build.

The `keyala://connect/<code>` URL and HTTPS `/connect/<code>` links on the exact production/staging hosts open the pairing preview. A link for another server is rejected with guidance to change it explicitly in Developer options; scanning never silently switches the server.
`keyala://requests/<request_id>` opens the authenticated request inspector;
notification taps use the same route. Enrollment accepts `keyala://enroll/en_<22 base64url characters>` and HTTPS `/enroll/<id>` on the exact production/staging hosts. Universal links arrive through `NSUserActivityTypeBrowsingWeb`; both QR scanning and link taps enforce the same parser and explicit server matching. Enrollment links remain pending through sign-in. Polling stops when the candidate is submitted, terminal, the view closes, or the session changes; the submitted candidate must be immutable on the backend before a final confirmation is accepted. App identity in the pairing preview is
developer-provided and is not verified by Keyala.

Contract checks run without the simulator:

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/ContractTests.swift -o /private/tmp/keyala-contract-tests
/private/tmp/keyala-contract-tests
```


## First use and account controls

A three-step first-use guide explains the personal experimental service, operator
trust, provider credits, pairing and request review. Completion is stored on this
device; reopen the guide in Settings > Getting started. Pairing and enrollment
links remain available while signing in.

Settings > Account separates ending this device’s server session, signing out
other devices, stopping app permissions and deleting the account. Deletion needs
an explicit DELETE confirmation and fresh Apple verification (identity token and
authorization code), or the test account’s own password/dev identity. Apple
verification is discarded if the account or server context changes. An old saved
session without auth_provider needs a fresh sign-in before deletion is offered.
These controls require the matching backend contract in docs/PLAN.md; an old
deployment does not gain them merely by installing the new app.

Run the native API client account checks against an isolated localhost mock with
development login enabled (never a shared or real-key server):

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/AccountLifecycleChecks.swift -o /private/tmp/keyala-account-checks
/private/tmp/keyala-account-checks http://127.0.0.1:8094
```

The check uses a unique fictional identity and covers other-session revocation,
stop-all, logout, failed reauthentication, deletion and fresh account recreation.
It does not prove live Apple token revocation or physical-device behavior.

## App language and OpenRouter routing

Choose Follow system, English, 繁體中文 or 日本語 in Settings > Language, or on
the first-use guide. The choice takes effect immediately, survives relaunch, and
does not sign out or recreate the current request review. OS-owned Apple sign-in
and permission dialogs follow the iPhone's language settings.

Settings > OpenRouter credits controls a server-side account preference, off by
default. The guide explains data forwarding and billing, can be hidden, and can
be reopened. Existing app connections keep their billing route; reconnect to
apply a different route. Pairing and request details show OpenRouter billing.
Only the server's supported models and text-only API features are eligible.

## keyala.io cutover

Production and staging now default to `https://app.keyala.io` and `https://staging.keyala.io`.
Previously saved built-in Render URLs move to the corresponding new domain on launch and are saved.
Custom servers remain unchanged. Sessions are scoped to their actual origin, so sign in again after
this built-in cutover; tokens are not copied between domains. For the first custom-domain release,
HTTPS connect/enrollment links on each service's old Render host are recognized as that same service.
Production and staging remain isolated, including manually pasted pairing URLs. Apple bundle ID and APNs topic stay `app.sorevan.masterkey`.

The temporary koala app icon and in-app mark use Claude's existing artwork. Getting started fits
one page per step at standard text size on iPhone 17 Pro; accessibility sizes can scroll.
Internal validation records and recording locations are kept locally. Public
walkthroughs and demo footage are in the [user guide](https://keyala.io/guide/).

## Web console sign-in

Open `https://app.keyala.io/console` on the computer. Scan its five-minute QR with
the iPhone Camera or Keyala's scanner. `/login/wl_…` links open a native review
showing the requesting browser's user agent, network country when available,
creation time, expiry, and the active server. These details are hints, not identity
verification. Only approve a QR from your own browser. Production and staging
links stay isolated; no session token appears in a link or QR.

Settings > Web password sets or removes a separate 12–200-character password for
the web console. The username is the account email shown there. Both password
changes and web sign-in approval follow the device authentication setting used by
request approvals. A web session is limited by the backend and expires after
12 hours; spending approvals and key changes remain on the phone.

The standalone integration check requires a disposable localhost backend with
`KEYALA_DEV_LOGIN=1` and `KEYALA_VENDOR_MOCK=1`:

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/WebAccessIntegrationChecks.swift -o /private/tmp/keyala-web-checks
KEYALA_TEST_URL=http://127.0.0.1:8097 /private/tmp/keyala-web-checks
```

It exercises one-time browser-session delivery, denial, password save/removal,
and the server's refusal to let a web session change a password or approve
another browser. All accounts and passwords are generated test data.

## Google accounts and passkeys (KEYALA-9)

Google creates its own Keyala identity, without an Apple account or email-based
linking. The app uses the system authentication browser with PKCE, state and nonce,
then sends the Google ID token to the selected backend for signature and identity
verification. The public iOS OAuth client is registered for `app.sorevan.masterkey`;
its reversed client-ID URL scheme is in Info.plist. There is no client secret in the
app and no Google SDK. Google tokens remain in memory only; the normal Keyala
session is stored in Keychain. Android can use its own allowlisted Google client ID
with the same backend endpoint.

The welcome screen reads `/v1/auth/methods` and shows the methods configured by that
server. Settings > Account > Passkeys adds and removes credentials. Adding requires
fresh identity verification. Signing in with a passkey returns the existing account,
including its original Apple/Google provider. Passkey private keys stay with the
system credential provider. The native UI requires user verification and accepts
only an RP ID equal to the current HTTPS server host. Production and staging use
separate RP IDs and separate credentials. The app has `webcredentials:` entitlements
for `app.keyala.io` and `staging.keyala.io`; custom servers need their own signed
associated-domain configuration. iOS 17.4 and later also pass exclusion hints to the
registration sheet; the backend enforces credential uniqueness on all supported OS
versions.

Account deletion requires a fresh Google/Apple identity or an existing passkey,
with the DELETE confirmation retained. Switching servers or accounts cancels native
authentication and discards stale results. Removing a passkey on Keyala does not
remove its saved entry from the user's credential manager.

Local contract and backend tests do not establish live Google consent, AASA CDN
propagation, signed-device passkey creation, credential-manager sync, or Android
operation. Those require the configured backend, associated-domain provisioning,
and actual devices. This source change does not upload or distribute a TestFlight
build.

The standalone native Passkey API check uses a disposable localhost mock backend
with development login enabled and `KEYALA_PUBLIC_URL=https://localhost` (the
transport remains local HTTP). It creates a fictional account and a test-only
P-256 credential, verifies enrollment requires fresh identity, exercises list /
remove / login, rejects replay, and deletes its account with a fresh assertion:

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/PasskeyIntegrationChecks.swift -o /private/tmp/keyala-passkey-checks
/private/tmp/keyala-passkey-checks http://127.0.0.1:8099
```

The blue Google authentication button uses the original full-color G artwork from
[Google's branding assets](https://developers.google.com/identity/branding-guidelines),
kept in `GoogleMark.imageset`. Its text remains localized and the authentication
flow is shared with the existing Google sign-in implementation.

## Sponsored coupons

This change is delivered to staging only. Select the staging server in Settings → Developer options before opening its coupon links. Production availability and TestFlight distribution are separate release steps.

Open `keyala://coupon/<code>`, open the selected server’s HTTPS `/coupon/<code>`
link, or use the Inbox scanner. The code field also accepts a case-sensitive
`KC-` code. If signed out, sign in to continue reviewing the same coupon. Confirm
the sponsor, model allowance, credit and claim deadline, then tap **Claim coupon**.
**Apps → Coupons** lists claimed credit, expiration and status. Active credit uses leaf-green cards; expired, exhausted and revoked coupons use muted cards. The claim ticket highlights the sponsor, value and app-only restriction. Tap **Flip to see how it works** for the three usage rules; **Back to coupon details** restores the provider, models and claim deadline. The brief first-entry hint and 3D flip are disabled with Reduce Motion, and both faces remain accessible to VoiceOver without reading hidden content.

The interface uses the system serif for the amount and supports English, Traditional Chinese and Japanese, including Dynamic Type. Recipient coupon JSON currently exposes remaining credit without its original value, so claimed cards show the remaining amount without a percentage or progress bar.

The app sends a separate connection request. Review the sponsor and choose
**Claim coupon and connect** or **Connect with coupon**. Keyala displays the
complete payload for each sponsored call and asks you to approve that call once.
The grant uses the coupon’s credit and stops accepting calls once the coupon is
unusable. It never charges a personal key automatically.

The native API interoperability check uses fictional accounts and a disposable
loopback backend running with `KEYALA_DEV_LOGIN=1`, `KEYALA_VENDOR_MOCK=1` and
`KEYALA_EMAIL_MOCK=1`. It exercises key-free sponsored pairing, claim retries,
review, mock approval and revocation even when the account has a personal key.

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/CouponIntegrationChecks.swift -o /private/tmp/keyala-coupon-checks
KEYALA_VENDOR_MOCK=1 /private/tmp/keyala-coupon-checks http://127.0.0.1:8096
```

### Coupon UI regression checks

Use fictional coupons on a disposable mock backend, never a live provider key.
For English, Traditional Chinese and Japanese, open an unclaimed coupon, flip to
its three usage rules, flip back, and claim it. Reopen the same link: it must show
claimed credit with no second claim action. Repeat flipping with Reduce Motion
on; the contents must switch without rotation or the entry hint. In VoiceOver,
check that only the visible face is read and that the flip button can be activated.
Check the largest accessibility text sizes, light and dark appearance, long app
names, active and unavailable cards, signed-out recovery, claim failure/retry,
and the empty list. All content and actions must remain reachable by scrolling.

## KEYALA-28 local integration

Use an isolated loopback backend with `KEYALA_DEV_LOGIN=1`, `KEYALA_VENDOR_MOCK=1`, Typst 0.15.1 and Noto CJK fonts. No real provider keys or paid calls are needed. The check creates fictional accounts/apps/keys, exercises two keys of one provider, explicit grant binding, rotation, UTC aggregates and filtered frozen statements, then removes the test account.

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/KeyManagementIntegrationChecks.swift -o /private/tmp/keyala-key-management-checks
/private/tmp/keyala-key-management-checks http://127.0.0.1:8128
```

Run from the repository root. Simulator builds and these checks do not establish physical-device acceptance, signing or TestFlight availability.

## Provider usage connections and widgets

In **Settings → Provider usage connections**, select a saved OpenRouter or
ElevenLabs key, confirm consent, then tap **Sync provider usage**. Check the
provider scope, source, sync time and unknown values in Settings and on the
separate card under **Keys**. Disconnect removes the imported reading from
Keyala. The provider key stays in **Keys**.

Run the API check against a disposable loopback backend started with
`KEYALA_DEV_LOGIN=1` and `KEYALA_VENDOR_MOCK=1`. It uses fictional keys for both
providers and deletes its disposable account.

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/UsageConnectionsIntegrationChecks.swift -o /private/tmp/keyala-usage-connections
/private/tmp/keyala-usage-connections http://127.0.0.1:8142
```

The medium **Keyala spending** and small **Keyala Inbox** widgets read a
snapshot from the App Group `group.app.sorevan.masterkey`. The app updates it
from the Keyala server while in the foreground and clears it on sign-out or
server change. The widget extension reads the snapshot and opens the corresponding
tab when tapped. Run the KEYALA-28 integration binary above with its loopback
URL followed by `--widget-only` to exercise the pending count and daily usage
without creating statements.

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Widgets/WidgetSnapshot.swift ios/Tests/WidgetSnapshotChecks.swift \
  -o /private/tmp/keyala-widget-checks
/private/tmp/keyala-widget-checks
xcodebuild -project ios/Keyala/Keyala.xcodeproj -scheme Keyala \
  -sdk iphonesimulator -configuration Debug CODE_SIGNING_ALLOWED=NO build
```

Before a physical-device build, the signing owner must register the App Group
in the Apple developer account and enable it for both `app.sorevan.masterkey`
and `app.sorevan.masterkey.widgets`, then refresh their provisioning profiles.
On a signed build, add both widgets to the Home Screen, open the app to refresh,
and verify the amounts, pending count, timestamps and tap destinations. Sign out
and check that each widget shows its empty state on its next system refresh.

## R6 compact screens

Expanded Keys and Apps actions show text labels beside their icons. Add provider
uses a local fallback catalog: Gemini (Google), Grok (X), and ElevenLabs can be
added to the watchlist as Coming soon placeholders, without enrolling a key.
Existing stored keys remain available. Settings identifies OpenAI and Anthropic
by their marks and keeps OpenRouter in the routing text.

Horizontal swipes move between the four main tabs, with no wraparound. Page
navigation is disabled in pushed screens, sheets, provider editing and expanded
action menus. Inbox segmented controls and rows with swipe actions retain their
own gestures; vertical scrolling remains independent.

Keys shows a 30-UTC-day total and a locally ordered provider watchlist. A successful
empty report displays zero; unavailable or unknown amounts display a dash.
The info button explains partial costs. Providers with stored keys cannot be
hidden. Drag the reorder handle, or use the accessible move actions; long-press a
row to reveal removal controls for providers without keys.

The floating add button opens key setup or statement history. Key setup offers
only supported methods. Apps uses compact rows and floating QR/Coupon actions;
its detail screen still has the full permission card and Change key. Settings
keeps explanations behind info buttons and preserves the swipe approval warning.
Successful actions announce a short toast; warnings remain readable in context.

The UI state checks do not contact a provider:

```sh
swiftc -module-cache-path /private/tmp/keyala-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift ios/Keyala/R6Models.swift \
  ios/Tests/R6PresentationChecks.swift -o /private/tmp/keyala-r6-checks
/private/tmp/keyala-r6-checks
```

On Apple silicon with a booted iOS simulator, the notice regression check exercises
the real AppStore without starting a session or contacting a server:

```sh
xcrun --sdk iphonesimulator swiftc \
  -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  -target arm64-apple-ios17.0-simulator \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift ios/Keyala/R6Models.swift \
  ios/Keyala/Widgets/WidgetSnapshot.swift ios/Keyala/AppStore.swift \
  ios/Tests/R6NoticeChecks.swift -o /private/tmp/keyala-r6-notices
xcrun simctl spawn booted /private/tmp/keyala-r6-notices
```

Provider removal is available from each Keys row's ellipsis menu, its accessibility
action, and the minus control in edit mode. Every removal requires typing the
displayed provider name (case-insensitive, surrounding whitespace ignored). The
confirmation lists stored keys and warns that deleting them breaks bindings until
apps receive another key; history and statements remain. Empty entries only leave
the local watchlist.

Stored keys are removed sequentially through the existing key-delete API. The
confirmed key ids are fixed, new ids require review, and partial failures leave the
provider visible with an explanation. A fresh read verifies no keys remain before
hiding it. Account changes cancel the operation. Calls already sending may finish.

Run the store safety checks with the simulator app's source dependencies:
```sh
xcrun --sdk iphonesimulator swiftc \
  -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  -target arm64-apple-ios17.0-simulator \
  -module-cache-path /private/tmp/keyala-swift-ios-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift ios/Keyala/R6Models.swift \
  ios/Keyala/Widgets/WidgetSnapshot.swift ios/Keyala/AppStore.swift \
  ios/Tests/ProviderRemovalChecks.swift -o /private/tmp/keyala-provider-removal
xcrun simctl spawn booted /private/tmp/keyala-provider-removal
```


## Usage display (KEYALA-34)

Keys and usage screens share a device-local **Money / Usage** preference (Money by
default). Money keeps the existing USD calculation; Usage shows reported input +
output tokens and changes totals, daily rows, tables and charts together. Both
token fields are required for a total: missing is “—”, and a reported zero remains
zero. Incomplete reporting is labelled; input/output counts remain available.
Provider observations retain their original USD/character units and timestamps.
There is no money-to-token or credit conversion. Approval budgets, statement
PDF/CSV and Widget snapshots keep their existing units. Each key’s detail links
to usage scoped to that key. The R6 presentation checks above cover unit selection,
unknown/zero/large values, partial reporting and local preference persistence.

## Privacy manifest

`Keyala/PrivacyInfo.xcprivacy` is an app resource declaring the required-reason
UserDefaults API with `CA92.1`: the app reads and writes its own settings such as
language, appearance, selected server and approval preferences. The widget shares
a bounded JSON file through App Groups and does not use UserDefaults in current
source. This API declaration does not replace the App Store privacy-label data
inventory. Re-audit both targets and inspect the Organizer privacy report whenever
APIs or dependencies change.
