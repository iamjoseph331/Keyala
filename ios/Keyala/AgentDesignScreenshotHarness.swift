#if DEBUG
import SwiftUI

struct AgentDesignScreenshotOptions {
    let screen: String
    let language: String
    let appearance: String
    let largeType: Bool
    let reduceMotion: Bool

    static func read(arguments: [String] = ProcessInfo.processInfo.arguments,
                     environment: [String: String] = ProcessInfo.processInfo.environment) -> Self? {
        guard Bundle.main.bundleIdentifier == "app.keyala.kfadesignqa" else { return nil }
        let argumentScreen: String? = arguments.firstIndex(of: "--kfa-design-a").flatMap { index in
            arguments.indices.contains(index + 1) ? arguments[index + 1] : nil
        }
        guard let screen = environment["KFA_DESIGN_A_SCREEN"] ?? argumentScreen else { return nil }
        func value(_ prefix: String, fallback: String) -> String {
            let key = prefix.replacingOccurrences(of: "=", with: "").replacingOccurrences(of: "--kfa-", with: "KFA_").uppercased()
            return environment[key] ?? arguments.first(where: { $0.hasPrefix(prefix) }).map { String($0.dropFirst(prefix.count)) } ?? fallback
        }
        return Self(screen: screen, language: value("--kfa-language=", fallback: "en"),
                    appearance: value("--kfa-appearance=", fallback: "dark"),
                    largeType: arguments.contains("--kfa-large-type") || environment["KFA_LARGE_TYPE"] == "1",
                    reduceMotion: arguments.contains("--kfa-reduce-motion") || environment["KFA_REDUCE_MOTION"] == "1")
    }

    var locale: Locale { Locale(identifier: language) }
    var colorScheme: ColorScheme { appearance == "light" ? .light : .dark }
}

@MainActor struct AgentDesignScreenshotHost: View {
    @EnvironmentObject private var store: AppStore
    let options: AgentDesignScreenshotOptions
    @State private var fixturesReady = false

    var body: some View {
        Group {
            if fixturesReady {
                screenshotScreen
            } else {
                Color.clear
            }
        }
        .environment(\.locale, options.locale)
        .environment(\.colorScheme, options.colorScheme)
        .environment(\.dynamicTypeSize, options.largeType ? .accessibility2 : .large)
        .transaction { transaction in
            if options.reduceMotion { transaction.disablesAnimations = true }
        }
        .preferredColorScheme(options.colorScheme)
        .task {
            guard !fixturesReady else { return }
            UserDefaults.standard.set(options.language, forKey: "appLanguage")
            UserDefaults.standard.set(options.appearance, forKey: "appearance")
            if options.screen == "interactive-root" {
                do { try await store.loadAgentInteractiveFixture() }
                catch { store.errorMessage = error.localizedDescription; store.showError = true }
            } else {
                store.loadAgentDesignFixtures(screen: options.screen)
            }
            fixturesReady = true
            if options.screen == "scan-fallback" {
                try? await Task.sleep(for: .seconds(1))
                NotificationCenter.default.post(name: .keyalaConnectApp, object: ConnectEntry.scan)
            }
            if options.screen == "interactive-root" {
                try? await Task.sleep(for: .seconds(1))
                NotificationCenter.default.post(name: .keyalaConnectApp, object: ConnectEntry.link)
            }
            guard options.screen == "connected-list" else { return }
            try? await Task.sleep(for: .milliseconds(8_500))
            store.showSuccess(String(format: localized("Connected %@"), "Claude Code"))
        }
    }

    @ViewBuilder private var screenshotScreen: some View {
        Group {
        switch options.screen {
        case "interactive-root", "scan-fallback": RootView()
        case "scan-guide":
            NavigationStack {
                LinearGradient(colors: [.gray, .black], startPoint: .topLeading, endPoint: .bottomTrailing)
                    .overlay { QRScanGuide() }
                    .ignoresSafeArea(edges: .bottom)
                    .localizedNavigationTitle("Scan Keyala QR")
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") {} } }
            }
        case "entry": NavigationStack { ConnectAppView(initialCode: "KY-7Q4M2XKD") }
        case "pairing-review": NavigationStack { ConnectAppView(initialCode: "KY-7Q4M2XKD", screenshotPreview: preview, screenshotReview: true) }
        case "connected-list": NavigationStack { GrantsView() }
        case "pending-inbox": NavigationStack { InboxView() }
        case "usage-picker": NavigationStack { VaultView() }
        case "request-review": NavigationStack { RequestDetailView(request: request("pending"), expandFullRequestOnAppear: true) }
        case "request-access": NavigationStack { RequestDetailView(request: request("pending"), showAccessOnAppear: true, initialAccessPolicy: Policy(mode: "count", remainingCount: 4)) }
        case "terminal-history": NavigationStack { InboxView(initialHistory: true) }
        case "active-ended-list": NavigationStack { GrantsView() }
        case "grant-detail": NavigationStack { GrantDetailView(grant: grant("active")) }
        case "grant-access-budget": NavigationStack { GrantDetailView(grant: grant("budget"), showAccessOnAppear: true) }
        case "grant-expiry-guard": NavigationStack { GrantDetailView(grant: grant("expiring"), showAccessOnAppear: true) }
        case "ended-detail": NavigationStack { GrantDetailView(grant: grant("ended")) }
        case "no-key": NavigationStack { ConnectAppView(initialCode: "KY-7Q4M2XKD", screenshotPreview: preview, screenshotReview: true) }
        default: NavigationStack { ConnectAppView(initialCode: "KY-7Q4M2XKD") }
        }
        }
        .overlay(alignment: .top) { R6SuccessToast() }
    }

    private var preview: ConnectPreview {
        ConnectPreview(kind: "agent", clientLabel: "Claude Code",
                       app: .init(name: "Local agent", homepage: nil), vendor: .gemini,
                       suggestedPolicy: nil, origin: nil, requiresAsk: true)
    }

    private func request(_ state: String) -> RequestRecord {
        AgentDesignScreenshotFixture.request(state)
    }

    private func grant(_ state: String) -> GrantRecord {
        AgentDesignScreenshotFixture.grant(state)
    }
}

enum AgentDesignScreenshotFixture {
    static func request(_ state: String) -> RequestRecord {
        let statuses: [String: String] = ["pending": "pending", "done": "completed", "denied": "denied", "expired": "expired", "uncertain": "uncertain", "failed": "failed", "approved": "approved", "sending": "sending"]
        var record = RequestRecord(id: "req_kfa_\(state)", appID: "app_local_agent", grantKind: "agent",
                                   appName: "Local agent", provider: .gemini, model: "gemini-3.6-flash",
                                   status: statuses[state] ?? state, createdAt: "2026-12-12T05:02:00Z",
                                   expiresAt: nil,
                                   payload: .object(["model": .string("gemini-3.6-flash"), "messages": .array([
                                       .object(["role": .string("user"), "content": .string("Summarize why the checkout flow fails after the agent grant changes and suggest the smallest fix.")])
                                   ])]),
                                   estimatedCostMicrousd: 70_000,
                                   actualCostMicrousd: state == "done" ? 38_000 : nil,
                                   response: nil, error: nil, isDemo: true)
        record.grantID = "gr_kfa_active"
        record.clientLabel = "Claude Code"
        record.keyLabel = GrantKeyLabel(id: "key_kfa_gemini", name: "Personal Gemini", vendor: .gemini, last4: "1234", removed: false)
        return record
    }

    static func grant(_ state: String) -> GrantRecord {
        let date: Date = state == "ended" ? .now.addingTimeInterval(-3600) : .now.addingTimeInterval(state == "expiring" ? 14 : 23 * 3600)
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime]
        var record = GrantRecord(id: state == "ended" ? "gr_kfa_ended" : "gr_kfa_active",
                                 appID: "app_local_agent", appName: "Local agent", provider: .gemini,
                                 model: "", maxRequests: state == "ended" || state == "budget" || state == "expiring" ? nil : 4, usedRequests: 3,
                                 budgetMicrousd: state == "ended" || state == "budget" || state == "expiring" ? 1_000_000 : nil, spentMicrousd: 80_000,
                                 reservedMicrousd: 0, expiresAt: formatter.string(from: date), trust: false,
                                 alertThresholdMicrousd: nil)
        record.kind = "agent"
        record.clientLabel = "Claude Code"
        record.keyID = "key_kfa_gemini"
        record.keyLabel = GrantKeyLabel(id: "key_kfa_gemini", name: "Personal Gemini", vendor: .gemini, last4: "1234", removed: false)
        return record
    }
}
#endif
