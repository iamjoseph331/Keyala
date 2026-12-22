# Keyala Android core beta

Native Kotlin and Compose, Android 9 / API 28 minimum, target and compile API 36,
Java 17, Gradle 8.11.1. Four tabs provide requests/history, connected apps, keys,
and account/security settings. The app talks to the existing public contract in
`docs/PLAN.md`. Google accounts remain separate from Apple accounts with the same email.

## Language, appearance and sign-in

Open the palette on the welcome screen or choose Language or Appearance in Settings.
Choose the system language, English, Traditional Chinese or Japanese. System,
light and dark appearances work with eucalyptus, ocean and plum accents.
Android 13 and later share the app language with Android Settings.

Passkey setup requires an HTTPS server advertising a matching RP ID. Before
registration or passkey sign-in the app checks for an Android association.
Credential Manager and server verification remain authoritative. The operator
account uses its Keyala sign-in password for fresh account verification.
Device unlock stays in the system prompt. An HTTP development server can still
use device authentication for sensitive actions without registering passkeys.

## Keys usage display

Keys starts in Money mode. Choose Usage to show Keyala's reported input and
output tokens in the overview, provider rows, and daily chart. The app remembers
your choice on this device. A missing token count appears as an em dash, and a
reported zero stays zero. Provider snapshots keep their original units and
sync times. Statements and the spending widget show cost in dollars.

## Build and local verification

Install Android platform 36 and a Java 17+ JDK, then set `ANDROID_HOME` to your SDK.
On this Mac the installed Android Studio JDK can run Gradle:

```sh
cd android
export JAVA_HOME='/Applications/Android Studio.app/Contents/jbr/Contents/Home'
export ANDROID_HOME="$HOME/Library/Android/sdk"
./gradlew :app:assembleStagingDebug :app:testStagingDebugUnitTest
./gradlew :app:connectedStagingDebugAndroidTest
./gradlew :app:bundleProductionRelease
```

APK: `app/build/outputs/apk/staging/debug/app-staging-debug.apk`.
The final command produces an **unsigned** production bundle unless the four upload
signing properties below are supplied. Build success alone does not establish Play
review, real Google/passkey sign-in, push delivery, or real-provider behavior.

Release builds use R8 and resource shrinking. Before uploading, run
`android analyze --analysis=optimization app/build/outputs/bundle/productionRelease/app-production-release.aab`
with the Android CLI. Keep the matching `app/build/outputs/mapping/productionRelease/mapping.txt`
privately with each release for crash retracing. Check the minified build on a phone
and a resizable tablet window. Rotate with the keyboard open, check navigation with
gestures and three buttons, and verify the embedded QR scanner in both orientations.

Flavors:

| Flavor | Package | Default API and verified App Link host |
|---|---|---|
| staging | `io.keyala.android.staging` | `https://staging.keyala.io` |
| production | `io.keyala.android` | `https://app.keyala.io` |

Use Settings / Help and about / Server (or the welcome screen) for an explicit self-hosted origin.
Only HTTPS is accepted in release. Debug additionally accepts HTTP on localhost,
127.0.0.1, ::1 and emulator host 10.0.2.2. Paths, credentials, queries and fragments
are rejected. Inbound links never change the selected server. A link for a different
HTTPS origin must be opened only after explicitly selecting that server.

The operator password sign-in is for a configured backend fallback account, and is
not a public email/password sign-up flow. For local mock testing, run the backend
with `KEYALA_VENDOR_MOCK=1` and a dedicated `KEYALA_PASSWORD_LOGIN` account, select
`http://10.0.2.2:<port>` on the emulator, then use Sign in with password. Fake vendor
keys must only be used on that mock backend. No paid provider call is required.

## Coupon recipient flow

Open `keyala://coupon/KC-…`, a selected-server HTTPS `/coupon/KC-…` link,
scan the QR, or enter the exact case-sensitive `KC-` code. A signed-out link
continues after sign-in to the same server. Apps → Coupons opens the list and
individual credit cards. No personal API key is required. Each sponsored call
still requires phone approval; expired, revoked or exhausted coupons stop and
never fall back to personal keys.

The ticket shows the eligible app, amount, provider, models, deadline and
validity; its lower section switches to three usage steps. Credit cards show
actual remaining USD only: the recipient API does not supply an original balance,
so there is no percentage or inferred progress. Controls use system font scaling,
semantic labels and static state changes that remain usable with reduced motion.

Claim disables duplicate taps. An uncertain claim result is recovered by a
read-only preview refresh; the app never automatically repeats the mutation.
Logout and server/account changes clear all Coupon data and cancel stale work.
Opening a link never changes the API server. Google Play App Link verification,
QR scanner availability, TalkBack and physical-device acceptance require the
configured device checks below. Staging mock accounts may be restricted from
claiming: keep that restriction and test with isolated local mock fixtures.

## Google, passkeys, Firebase and Play setup

Keep local values in ignored `~/.gradle/gradle.properties`, an ignored local Gradle
properties file supplied by your build environment, or CI secret inputs. Do not
commit credentials, keystores or `google-services.json`.

- `KEYALA_GOOGLE_WEB_CLIENT_ID`: Google web/server OAuth audience used by Credential
  Manager. Add the audience to backend `KEYALA_GOOGLE_CLIENT_IDS`. Configure the
  Android OAuth client with each package and its signing SHA-1 in Google Console.
- Backend `KEYALA_ANDROID_PACKAGE` and `KEYALA_ANDROID_CERT_SHA256` must name the
  matching package and signing certificate(s) for Digital Asset Links. Verify
  `/.well-known/assetlinks.json` and the server's stable passkey RP ID before testing.
  Configure staging and production separately. For Play installs use the **Play app
  signing** certificate, not just the local upload certificate.
- Optional FCM build properties: `KEYALA_FIREBASE_APP_ID`, `KEYALA_FIREBASE_API_KEY`,
  `KEYALA_FIREBASE_PROJECT_ID`, `KEYALA_FIREBASE_SENDER_ID`. All four must be present
  to initialize Firebase. No Google Services Gradle plugin or JSON config is needed.
  The matching backend Firebase service credentials are managed by the operator.
  Without configuration, foreground SSE and 5-second fallback polling still work.
- Android 13+ notification permission is requested only from the Settings button.
  Notifications are generic and open authenticated detail; no lock-screen approval.
- Upload signing properties (all four, or none): `KEYALA_KEYSTORE_PATH` (absolute path
  outside this repository), `KEYALA_KEYSTORE_PASSWORD`, `KEYALA_KEY_ALIAS`,
  `KEYALA_KEY_PASSWORD`. Run `./gradlew :app:bundleProductionRelease` with these in
  your secure environment, enroll in Play App Signing, and upload the signed AAB
  manually to the authorized invite-only test track. This repository does not
  create Play releases, invitations, or a production deployment automatically.

## Safety and data

Session ciphertext is stored in app-private no-backup storage, encrypted with an
Android Keystore AES-GCM key and authenticated to the canonical API origin. Server
switching restores only that origin's session; logout clears the selected session,
all loaded account data, pending push registration and notifications. Provider keys
are write-only and passwords/key entry fields stay in transient UI memory.

Every API mutation disables automatic retries and redirects. OAuth callbacks only
trigger an authenticated flow-status fetch. Request and link selections have
revisions so a delayed response or suspended device-auth prompt cannot approve a
different review. All account/server work is cancelled on context changes; a stale
response cannot populate a newly selected account. Pending connect/enroll/login
links remain through sign-in. First grants are Ask-only when required by the server.

Full original payload/response JSON is selectable without truncation, including
integers beyond JavaScript's exact-number range. Request review displays the
original model, billing vendor and routed upstream model separately. Missing actual
cost is shown as unknown; it is never replaced with the estimate. Purged content
has an explicit notice. Stop-all cannot recall requests already sent to providers.

English, Traditional Chinese and Japanese resources follow the system language.
The layout supports dark mode, scrolling, system font scaling and labeled controls.
The QR scanner uses bundled ZXing and requests camera access when opened.
It decodes frames on-device and releases the camera when paused or closed.
Camera hardware is optional. Enter a code manually if permission is denied.
Scanned links use the same origin and review checks as incoming links.

## Beta scope and acceptance

This beta includes Google/passkey sign-in, passkey management and fresh account
reauthentication, key add/delete and OpenRouter OAuth, connection/enrollment/web-login
reviews, request approval scopes/denial/history, grant policy edits/revocation,
OpenRouter routing preference, web-console password, stop-all, other-session revoke,
logout and irreversible account deletion. Apple-origin accounts require an existing
passkey for fresh identity on Android; Apple account creation remains on iOS.

Plaza listing/review, developer-console editing, tablet-specific layouts,
background execution and offline approvals are outside this core beta. Requests
always require a reachable server; FCM and real device identity integrations need
matching external configuration and independent device acceptance.

Before inviting testers verify on physical devices: Google and passkey enrollment,
sign-in/cancellation, release App Links, QR, Custom Tabs OAuth success/cancel/expiry,
FCM while foreground/background/terminated, account/server switches with in-flight
work, optional device authentication on API28 and current Android, all three locales
with large text/TalkBack, no-network recovery, and Play-signed installation/update.

## Joseph：建立 Google、Firebase 與 Play 設定

若沿用既有 Keyala Google Cloud 專案，將 Android 加入同一個專案即可；Google 登入、Firebase 與後端的 project ID 要對應同一套設定。

1. **Google 登入**：在 [Google Auth Platform](https://console.cloud.google.com/auth/clients) 的 Clients 建立 Android client。Staging package 是 `io.keyala.android.staging`，正式版是 `io.keyala.android`。輸入對應簽章的 **SHA-1**，本機 debug 指紋可用 `./gradlew :app:signingReport` 查看。另建立或沿用一個 **Web application client**，將其 client ID 設為 `KEYALA_GOOGLE_WEB_CLIENT_ID`，並加入對應伺服器的 `KEYALA_GOOGLE_CLIENT_IDS`。App 不需要 Web client secret。若 consent screen 尚在測試，將測試者加入 Test users。[Credential Manager 官方文件](https://developer.android.com/identity/sign-in/credential-manager-siwg-implementation)。
2. **Firebase App**：開啟 [Firebase Console](https://console.firebase.google.com/)，建立專案時選擇現有 Google Cloud 專案，再 Add app → Android。先登記 staging package，正式版另登記一個 App；不需要啟用 Analytics、Firebase Authentication 或 Firestore。下載 `google-services.json` 留在本機，將 `mobilesdk_app_id`、`current_key`、`project_id`、`project_number` 分別填入上方的 `KEYALA_FIREBASE_APP_ID`、`KEYALA_FIREBASE_API_KEY`、`KEYALA_FIREBASE_PROJECT_ID`、`KEYALA_FIREBASE_SENDER_ID`。本專案使用手動初始化，不需套用 Console 的 google-services Gradle plugin 範例。[既有專案設定](https://firebase.google.com/docs/projects/use-firebase-with-existing-cloud-project)、[Android 註冊](https://firebase.google.com/docs/android/setup)。
3. **後端 FCM**：確認 Google Cloud 已啟用 Firebase Cloud Messaging API。在 IAM 建立專用 service account，僅授予傳送 FCM 所需權限，建立 JSON key 並保存於本機 secret 管理。其完整 JSON 以 `KEYALA_FCM_SERVICE_ACCOUNT_JSON` 設於 staging 後端；`KEYALA_FCM_PROJECT_ID` 通常可省略。這份 JSON 含私鑰，與上一步 Android 的 `google-services.json` 不同，不能放入 APK、Git 或聊天。[FCM server 授權](https://firebase.google.com/docs/cloud-messaging/auth-server)。
4. **Passkey 與 App Links**：`./gradlew :app:signingReport` 同時列出 **SHA-256**。Staging 後端設定 `KEYALA_ANDROID_PACKAGE=io.keyala.android.staging`、`KEYALA_ANDROID_CERT_SHA256=<SHA-256>`，保留 RP `staging.keyala.io`；正式後端對應 `io.keyala.android` 與 `app.keyala.io`。OAuth 的 SHA-1 與這裡的 SHA-256 用途不同。確認該網域 `/.well-known/assetlinks.json` 的 package／指紋正確。
5. **Play 邀請測試**：在 [Play Console](https://play.google.com/console/) 建立開發者帳號並依流程完成驗證，Create app → Keyala。第一批 staging 需使用 `io.keyala.android.staging` 的獨立 App 項目；正式 package 之後使用另一個 App 項目。先選 Test and release → Testing → Internal testing，設定 Play App Signing，使用本機保管的 upload key 簽署 staging release AAB，再加入測試者清單、取得 opt-in link。先驗證自己能安裝，再由 Joseph 決定邀請名單與發送。[Internal testing 官方流程](https://support.google.com/googleplay/android-developer/answer/9845334)。
6. **Play 簽章回填**：Play 安裝版使用 App signing certificate，而非本機 debug 或 upload certificate。將 Play Console App integrity 的 App signing **SHA-1** 加入 Android OAuth client，**SHA-256** 加入對應後端的 assetlinks 設定；保留要繼續測試的 debug 指紋。完成後在 Play 安裝版重測 Google、Passkey、App Links 與 FCM。

帳號／憑證設定完成前，仍可用隔離的 mock 後端測試核心流程；mock 成功不代表真實登入、推播或 Play 分發已驗收。


## Implementation verification

See the [Traditional Chinese Android acceptance checklist](ACCEPTANCE.zh-Hant.md) for device, integration and isolated-account tests.

Local checks cover 9 JVM tests (API origins, links, policies, selection revisions,
no automatic mutation retries/redirects, cancellation and stale push session tags),
plus an Android Keystore instrumentation test for encrypted persistence, origin
isolation, ciphertext relocation rejection and selective clearing. Lint, staging
APK and unsigned production AAB builds are checked. The real Rust mock backend was
used from an API36 emulator for operator sign-in, Ask-only pairing, one-call
approval/completion, expiry, denial and receipt rendering. English, Traditional
Chinese and Japanese receipt layouts were inspected, including Japanese dark mode
with larger text. This is local mock evidence, not hosted or physical-device proof.

Before inviting testers: complete Google/Firebase/signing configuration above;
verify real Google consent, passkey create/sign-in/reauthentication, QR scanner,
OpenRouter return/cancel, FCM foreground/background/cold-start and session cleanup,
Play-installed App Links, live TalkBack and an Android 9 device. Deploy the iOS
foreground re-registration update with the session-device migration: old unbound
APNs registrations are intentionally invalidated. Staging/production promotion remains a separate release decision.
