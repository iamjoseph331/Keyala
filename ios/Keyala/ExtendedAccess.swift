#if DEBUG
import SwiftUI
import LocalAuthentication

// Local presentation models only. No wire format, persistence or live adapter.
enum ExtendedAccess {
    enum Wait: Int, CaseIterable {
        case ten = 600, thirty = 1800, hour = 3600, day = 86400
    }
    enum Connection: Int, CaseIterable {
        case day = 86400, week = 604800, fortnight = 1209600, month = 2592000
    }
    enum Change: Hashable {
        case enable, disable, wait(Wait), pair(Connection)
    }
    struct Scope: Equatable {
        let account: String
        let revision: String
        var enabled = false
        var wait = Wait.ten
        // Only affected items, with identifying labels supplied by the host.
        var connections: [String] = []
        var requests: [String] = []
        var pairingID: String?
        var codeExpiry: Date?

        func allows(_ change: Change) -> Bool {
            switch change {
            case .enable: return !enabled && pairingID == nil
            case .disable: return enabled && pairingID == nil
            case .wait(let value): return enabled && pairingID == nil && value != wait
            case .pair(let value): return pairingID?.isEmpty == false && codeExpiry != nil && enabled && value != .day
            }
        }

        func needsAuthentication(_ change: Change) -> Bool {
            switch change {
            case .enable, .pair: return true
            case .wait(let value): return value.rawValue > wait.rawValue
            case .disable: return false
            }
        }
    }

    struct ServerClock {
        let serverTime: Date
        var sampled = ContinuousClock.now

        func time(at instant: ContinuousClock.Instant = .now) -> Date {
            let elapsed = sampled.duration(to: instant).components
            return serverTime.addingTimeInterval(Double(elapsed.seconds) + Double(elapsed.attoseconds) / 1e18)
        }
    }

    struct Snapshot {
        let scope: Scope
        let clock: ServerClock
        var capability: Bool?

        var available: Bool {
            capability == true && !scope.account.isEmpty && !scope.revision.isEmpty &&
            (scope.enabled || scope.wait == .ten) &&
            (scope.pairingID == nil || (scope.codeExpiry ?? .distantPast) > clock.time())
        }
    }

    struct Pending: Equatable {
        let id: String
        let revision: String
        let created: Date
        let expiry: Date // effective deadline, already capped by parent
        func requiresReview(at time: Date) -> Bool {
            time < expiry && time.timeIntervalSince(created) >= 600
        }
        func remaining(at time: Date) -> Int {
            Int(ceil(max(0, expiry.timeIntervalSince(time))))
        }
        func stillCurrent(_ latest: Pending?, at time: Date) -> Bool {
            latest == self && !id.isEmpty && !revision.isEmpty && created <= time && time < expiry
        }
    }

    enum Outcome: Error { case cancelled, unavailable, failed, stale, saveFailed, submitted }

    static func authenticate(reason: String) async throws {
        let context = LAContext()
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { throw Outcome.unavailable }
        do {
            let success = try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
            if !success { throw Outcome.failed }
        } catch let error as LAError {
            switch error.code {
            case .userCancel, .systemCancel, .appCancel: throw Outcome.cancelled
            default: throw Outcome.failed
            }
        }
    }

    // Called only from the explicit confirmation button. Local authentication
    // is never server proof. A future adapter must obtain fresh, bound proof
    // and perform an atomic revision check before reporting success.
    @MainActor static func confirm(
        _ change: Change, reviewed: Snapshot,
        verify: () async throws -> Void,
        refresh: () async -> Snapshot?,
        submit: (Scope, Change) async -> Bool
    ) async -> Outcome {
        guard reviewed.available, reviewed.scope.allows(change) else { return .stale }
        if reviewed.scope.needsAuthentication(change) {
            do { try await verify() }
            catch let error as Outcome { return error }
            catch { return .failed }
        }
        guard !Task.isCancelled, let latest = await refresh(), latest.available,
              latest.scope == reviewed.scope, !Task.isCancelled else { return .stale }
        return await submit(latest.scope, change) ? .submitted : .saveFailed
    }
}

struct AccessCopy {
    let locale: Locale
    func callAsFunction(_ en: String, _ zh: String, _ ja: String) -> String {
        switch locale.language.languageCode?.identifier {
        case "zh": zh
        case "ja": ja
        default: en
        }
    }
    func duration(_ seconds: Int) -> String {
        switch seconds {
        case 600, 1800: return self("\(seconds/60) minutes", "\(seconds/60) 分鐘", "\(seconds/60) 分")
        case 3600: return self("1 hour", "1 小時", "1 時間")
        case 86400: return self("24 hours", "24 小時", "24 時間")
        default: return self("\(seconds/86400) days", "\(seconds/86400) 天", "\(seconds/86400) 日間")
        }
    }
    func date(_ date: Date) -> String {
        date.formatted(Date.FormatStyle(date: .numeric, time: .standard).locale(locale))
    }
    var warning: String {
        self("Older requests may be outdated. Review them before approving. Anyone with a stolen agent credential could use your permissions for longer. Connections over 24 hours require approval every time. Budgets stay unchanged. Revoke anytime.",
             "延長等待時間後，請求可能已經過時。批准前請重新檢查內容。若有人取得 Agent 的授權憑證，就可能在較長期間內使用你授予的權限。超過 24 小時的 Agent 連線，每次請求都需要你批准。預算不變。你可以隨時撤銷授權。",
             "古いリクエストは承認前に内容を再確認してください。認証情報が盗まれると、エージェントの権限が長期間悪用されるおそれがあります。24 時間を超える接続は毎回承認が必要です。予算は変わりません。いつでも取り消せます。")
    }
}

extension ExtendedAccess {
    struct Controls: View {
        let refresh: () async -> Snapshot?
        let submit: (Scope, Change) async -> Bool
        @Environment(\.locale) private var locale
        @Environment(\.scenePhase) private var phase
        @State private var snapshot: Snapshot?
        @State private var choice: Change?
        @State private var running: Change?
        @State private var outcome: Outcome?
        private var t: AccessCopy { AccessCopy(locale: locale) }

        var body: some View {
            VStack(alignment: .leading) {
                if let snapshot, snapshot.available, snapshot.scope.pairingID == nil || snapshot.scope.enabled {
                    let scope = snapshot.scope
                    if scope.pairingID != nil {
                        Picker(t("Agent connection", "Agent 連線", "エージェント接続"),
                               selection: Binding(get: { Connection.day }, set: { choice = .pair($0) })) {
                            ForEach(Connection.allCases, id: \.self) { Text(t.duration($0.rawValue)).tag($0) }
                        }
                    } else {
                        Toggle(t("Extended Access", "延長授權", "アクセス期間の延長"),
                               isOn: Binding(get: { scope.enabled }, set: { choice = $0 ? .enable : .disable }))
                        if scope.enabled {
                            Picker(t("Approval window", "等待批准", "承認待ち時間"),
                                   selection: Binding(get: { scope.wait }, set: { choice = .wait($0) })) {
                                ForEach(Wait.allCases, id: \.self) { Text(t.duration($0.rawValue)).tag($0) }
                            }
                        }
                    }
                }
                if running != nil { ProgressView() }
                if let outcome { Text(status(outcome)).font(.footnote) }
            }
            .disabled(running != nil || phase != .active)
            .alert(t("Extended Access", "延長授權", "アクセス期間の延長"),
                   isPresented: Binding(get: { choice != nil }, set: { if !$0 { choice = nil } }),
                   presenting: choice) { change in
                Button(t("Cancel", "取消", "キャンセル"), role: .cancel) { outcome = .cancelled }
                let risk = snapshot?.scope.needsAuthentication(change) == true
                Button(risk ? t("I understand the risks. Continue", "我了解風險，繼續", "リスクを理解して続ける")
                       : t("Confirm", "確認", "確定"), role: change == .disable ? .destructive : nil) {
                    running = change
                    outcome = nil
                }
            } message: { change in
                if let snapshot { Text(message(change, snapshot)) }
            }
            .task(id: phase) {
                if phase == .background {
                    choice = nil
                    snapshot = nil
                    running = nil
                } else if phase == .active && running == nil {
                    choice = nil
                    snapshot = nil
                    let fresh = await refresh()
                    if !Task.isCancelled { snapshot = fresh }
                }
            }
            .task(id: running) {
                guard let running, let snapshot else { return }
                let result = await confirm(running, reviewed: snapshot, verify: {
                    try await authenticate(reason: t("Verify this access change", "驗證本人以變更授權", "アクセス期間の変更を認証してください"))
                }, refresh: refresh, submit: submit)
                guard !Task.isCancelled else { return }
                self.snapshot = nil
                outcome = result
                let fresh = await refresh()
                guard !Task.isCancelled else { return }
                self.snapshot = fresh
                self.running = nil
            }
        }

        private func status(_ result: Outcome) -> String {
            switch result {
            case .cancelled: t("Cancelled", "已取消", "キャンセルしました")
            case .unavailable: t("Device authentication unavailable", "無法使用裝置驗證", "端末認証を利用できません")
            case .failed: t("Authentication failed", "驗證失敗", "認証に失敗しました")
            case .stale: t("Check the latest status and try again.", "請確認最新狀態後重試。", "最新の状態を確認して再試行してください。")
            case .saveFailed: t("Couldn’t save changes", "無法儲存變更", "保存できませんでした")
            case .submitted: t("Confirmed", "已確認", "確認しました")
            }
        }

        private func message(_ change: Change, _ snapshot: Snapshot) -> String {
            let scope = snapshot.scope
            switch change {
            case .enable:
                return t("Off → On. Unlocks options only. Existing deadlines stay unchanged.",
                         "關閉 → 開啟。只解鎖選項，既有期限不變。", "オフ → オン。選択肢が増えます。既存の期限は変わりません。") + "\n\n" + t.warning
            case .disable:
                return [t("Reset to 10 minutes and 24 hours. Ordinary grants stay active. Forwarded requests cannot be recalled.",
                          "還原為 10 分鐘與 24 小時。一般授權不變。已轉送的請求無法追回。",
                          "10 分と 24 時間に戻します。通常の許可は維持されます。転送済みのリクエストは取り消せません。"),
                        t("Revoke connections", "撤銷連線", "取り消す接続") + " (\(scope.connections.count))",
                        scope.connections.joined(separator: "\n"),
                        t("Cancel pending requests", "取消待批准請求", "キャンセルする承認待ちリクエスト") + " (\(scope.requests.count))",
                        scope.requests.joined(separator: "\n")].joined(separator: "\n")
            case .wait(let wait):
                let detail = t("New app and agent requests only. Expires after the selected interval from creation. Coupons and pairing codes stay at 10 minutes.",
                               "僅適用於新 App 與 Agent 請求，自建立起算。Coupon 與配對碼仍為 10 分鐘。",
                               "新しいアプリとエージェントのリクエストのみ、作成時から計算します。クーポンとペアリングコードは 10 分のままです。")
                return "\(t.duration(scope.wait.rawValue)) → \(t.duration(wait.rawValue))\n" + detail +
                    (scope.needsAuthentication(change) ? "\n\n" + t.warning : "")
            case .pair(let duration):
                let estimate = snapshot.clock.time().addingTimeInterval(Double(duration.rawValue))
                return "\(t.duration(86400)) → \(t.duration(duration.rawValue))\n" +
                    t("This pairing only, from approval. No renewal. Estimated expiry if approved now",
                      "僅限此次配對，自批准起算，不自動續期。現在批准的預計到期時間",
                      "今回のペアリングのみ、承認時から有効です。自動更新なし。今承認した場合の有効期限") +
                    "\n\(t.date(estimate))\n\n" + t.warning
            }
        }
    }

    struct PendingDetails: View {
        let request: Pending
        let refresh: () async -> (Snapshot, Pending)?
        @Environment(\.scenePhase) private var phase
        @State private var current: Snapshot?
        let reject: (String) -> Void
        @Environment(\.locale) private var locale

        var body: some View {
            let t = AccessCopy(locale: locale)
            TimelineView(.periodic(from: .now, by: 1)) { _ in
                if let current, current.available, phase == .active {
                    details(t, now: current.clock.time())
                }
            }
            .task(id: phase) {
                current = nil
                guard phase == .active, let (fresh, latest) = await refresh(),
                      request.stillCurrent(latest, at: fresh.clock.time()), !Task.isCancelled else { return }
                current = fresh
            }
        }

        private func details(_ t: AccessCopy, now: Date) -> some View {
            let seconds = request.remaining(at: now)
            return VStack(alignment: .leading) {
                LabeledContent(t("Created", "建立時間", "作成日時"), value: t.date(request.created))
                LabeledContent(t("Expires", "到期時間", "有効期限"), value: t.date(request.expiry))
                if request.stillCurrent(request, at: now) {
                    LabeledContent(t("Remaining", "剩餘時間", "残り時間"),
                                   value: String(format: "%02d:%02d:%02d", seconds/3600, seconds/60%60, seconds%60))
                        .monospacedDigit()
                    if request.requiresReview(at: now) {
                        Label(t("At least 10 minutes old. Review before approving.", "已等待至少 10 分鐘，批准前請重新檢查。", "10 分以上経過しました。承認前に再確認してください。"), systemImage: "exclamationmark.triangle")
                    }
                    Button(t("Reject", "拒絕", "拒否"), role: .destructive) { reject(request.id) }
                } else {
                    Text(t("No longer available", "已失效", "無効です"))
                }
            }
        }
    }
}
#endif
