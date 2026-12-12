# Agent mobile regression checks

KEYALA-43 extends the existing Agent UI. Pairing supports four- and eight-character
KY codes. Preview uses Ask only; request approval offers once, count (including the
current call), or budget. Agent grants cannot use trust or change their bound key.
Unknown vendors retain their wire name. Caller identity comes from the request,
independently of whether grants have loaded. A missing, null or unknown
`grant_kind` requires full review and cannot enable trust or swipe approval.

## Reproducible checks

From the repository root, run the host contract suite:

```sh
swiftc -module-cache-path /private/tmp/keyala-agent-swift-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift \
  ios/Tests/ContractTests.swift -o /private/tmp/keyala-agent-contracts
/private/tmp/keyala-agent-contracts
```

Run store checks on an isolated Apple silicon iOS simulator. They do not start a
session or contact a server. Supply the simulator UUID explicitly; do not use
another person's booted simulator.

```sh
xcrun --sdk iphonesimulator swiftc \
  -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  -target arm64-apple-ios17.0-simulator \
  -module-cache-path /private/tmp/keyala-agent-ios-modules \
  ios/Keyala/Models.swift ios/Keyala/Networking.swift ios/Keyala/R6Models.swift \
  ios/Keyala/Widgets/WidgetSnapshot.swift ios/Keyala/AppStore.swift \
  ios/Tests/AgentStoreChecks.swift -o /private/tmp/keyala-agent-store
xcrun simctl spawn YOUR_ISOLATED_SIMULATOR_UUID /private/tmp/keyala-agent-store
```

`AgentStoreChecks` covers stale dialog snapshots, missing/unknown caller kinds,
terminal or removed requests, mandatory review, and forbidden Agent trust/rebind.
It checks store guards; it does not automate Face ID or a suspended LAContext.

In `android/`, with Java 17+ and Android SDK 36 configured:

```sh
./gradlew :app:testStagingDebugUnitTest :app:lintStagingDebug \
  :app:assembleStagingDebug :app:bundleProductionRelease
```

`AgentRequestDecisionTest` suspends device verification, changes the current
request or selection, then resumes it. The real approval path uses this checked
helper. Missing, mismatched or terminal requests cannot reach the decision POST;
trust reads the latest request's caller kind. Cancellation propagates.
`AgentPolicyErrorTest` preserves server explanations for the two Agent policy
errors alongside localized UI copy, without exposing other raw errors.

## Acceptance still requiring devices

- English, Japanese and Traditional Chinese: preview, request, count/budget,
  Apps list and grant detail, including expired connection and pairing again.
- Light/dark appearance, largest accessibility text, long caller/vendor labels,
  scroll access to all controls, VoiceOver and TalkBack reading/action order.
- Device verification interrupted by expiry, revoke, navigation or account change;
  failed verification must never send an approval.
- Eight-character custom/universal links from a fresh launch and after sign-in.
- Real adapter end-to-end acceptance depends on KEYALA-50. Provider acceptance
  and vendor/TTS review belong to their own gates and KEYALA-48.

Mock API, simulator layout, physical-device accessibility, real adapter and paid
provider evidence must be recorded separately. These checks do not authorize
production flags, deployment, store uploads or provider spend.
