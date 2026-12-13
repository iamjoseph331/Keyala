# Keyala For Agents: Design A

Design A reuses Connect, request review and Apps management on iOS and Android.
Connect entry and Review are separate steps. Agent connections start with Ask;
request access can then use Once, Next calls or Budget. Agent access never offers
Trust, and changing access never extends the connection's 24-hour lifetime.

Apps rows use a terminal tile without an Agent badge. Reviews identify the local
Agent and mark its name as self-reported. Keys remain locked to the connection.
Ended connections offer Pair again and Remove from list. History distinguishes
unknown final cost from reported cost and never offers to retry uncertain calls.

Coupon entry and its claim, date, navigation and account-isolation behavior are
preserved. Provider keys and real account data are not used in screenshot fixtures.

## iOS simulator screenshots

These native screenshots use synthetic data in the dedicated QA bundle. They show layout, not physical-device or screen-reader acceptance. Android screenshots and manual walkthrough are assigned to Joseph.

| State | Light | Dark |
| --- | --- | --- |
| Connect entry | [Light](ios/entry-light.png) | [Dark](ios/entry-dark.png) |
| Review connection | [Light](ios/pairing-review-light.png) | [Dark](ios/pairing-review-dark.png) |
| Connected toast and list | [Light](ios/connected-list-light.png) | [Dark](ios/connected-list-dark.png) |
| Pending Inbox | [Light](ios/pending-inbox-light.png) | [Dark](ios/pending-inbox-dark.png) |
| Review request | [Light](ios/request-review-light.png) | [Dark](ios/request-review-dark.png) |
| Request access: Next calls | [Light](ios/request-access-count-light.png) | [Dark](ios/request-access-count-dark.png) |
| Terminal history | [Light](ios/terminal-history-light.png) | [Dark](ios/terminal-history-dark.png) |
| Active and ended connections | [Light](ios/active-ended-list-light.png) | [Dark](ios/active-ended-list-dark.png) |
| Connection detail | [Light](ios/grant-detail-light.png) | [Dark](ios/grant-detail-dark.png) |
| Connection access: Budget | [Light](ios/grant-access-budget-light.png) | [Dark](ios/grant-access-budget-dark.png) |
| Ended detail | [Light](ios/ended-detail-light.png) | [Dark](ios/ended-detail-dark.png) |
| No key | [Light](ios/no-key-light.png) | [Dark](ios/no-key-dark.png) |

Additional large-text views: [Traditional Chinese request review](ios/request-review-zh-Hant-large.png) and [Japanese access](ios/grant-access-ja-large.png). On an iPhone 15 simulator, the large-text request content and access controls were reached and operated using the accessibility interface; this is not a VoiceOver acceptance test.

## Verification

On an iPhone 15 simulator with a separate localhost mock and an in-memory QA session, a four-character App code opened its review after an injected 503 was shown and the same code was retried. A synthetic invalid Coupon code opened the Coupon page and displayed its not-found state. This is routing evidence, not a successful Coupon claim or a real-provider test.

The automated checks cover request identity and payload changes after device
authentication, missing or expired connections, rejected Trust/key changes, and
session/selection invalidation. Layout fixtures do not exercise biometric hardware.

The native API integration uses the current Rust server with vendor and email mock
mode enabled, an isolated database and fake keys. It covers Ask-only pairing,
count/budget access, fixed expiry, completion, revocation and stale approval. The
expired/uncertain history amounts in the screenshot data are synthetic display
fixtures; they do not establish real provider delivery or accounting behavior.

Android's automated checks run with Java 17+ and Android SDK 36:

```sh
cd android
./gradlew :app:testStagingDebugUnitTest :app:lintStagingDebug \
  :app:assembleStagingDebug :app:bundleProductionRelease
```

The iOS screenshot host is compiled only in Debug and requires the exact
`app.keyala.kfadesignqa` bundle identifier. Its screenshot states use the production
SwiftUI views without account or push networking. The separate `interactive-root`
state connects only to localhost mock using an in-memory session. The gallery uses
synthetic data and contains no real account or provider-key data.
The ordinary App and Widget retain their shipping bundle identifiers.

```sh
xcodebuild -project ios/Keyala/Keyala.xcodeproj -scheme Keyala \
  -configuration Debug -sdk iphonesimulator \
  -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath /private/tmp/keyala-design-a \
  KEYALA_APP_BUNDLE_ID=app.keyala.kfadesignqa \
  KEYALA_WIDGET_BUNDLE_ID=app.keyala.kfadesignqa.widgets \
  CODE_SIGNING_ALLOWED=NO build
```

After installing that build on a dedicated simulator, select a screenshot state
with `SIMCTL_CHILD_KFA_DESIGN_A_SCREEN`, language with `SIMCTL_CHILD_KFA_LANGUAGE`
(`en`, `zh-Hant`, `ja`), and appearance with `SIMCTL_CHILD_KFA_APPEARANCE`
(`light`, `dark`) when launching with `xcrun simctl launch`.
Confirm the native view has rendered before capturing it. The connected toast
requires its own capture timing because it disappears after 2.5 seconds.

See [the public interaction specification](../keyala-for-agents.md#151-手機實作規格design-aios-與-android-同步)
and [the API contract](../PLAN.md).
The final change records its automated checks and remaining device acceptance in
the implementation pull request.
