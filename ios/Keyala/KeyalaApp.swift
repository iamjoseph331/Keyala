import SwiftUI
import UIKit

@main
struct KeyalaApp: App {
    @Environment(\.scenePhase) private var scenePhase
    @UIApplicationDelegateAdaptor(APNSDelegate.self) private var appDelegate
    @StateObject private var store = AppStore()
    @AppStorage("appLanguage") private var appLanguage = AppLanguage.system.rawValue
    @AppStorage("appearance") private var appearance = AppearancePreference.system.rawValue

    private var preferredScheme: ColorScheme? {
        switch AppearancePreference(rawValue: appearance) ?? .system {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }

    var body: some Scene {
#if DEBUG
        let screenshotOptions = AgentDesignScreenshotOptions.read()
#endif
        WindowGroup {
            Group {
#if DEBUG
                if let screenshotOptions {
                    AgentDesignScreenshotHost(options: screenshotOptions)
                } else {
                    RootView()
                }
#else
                RootView()
#endif
            }
                .environmentObject(store)
                .environment(\.locale, (AppLanguage(rawValue: appLanguage) ?? .system).locale)
#if DEBUG
                .preferredColorScheme(screenshotOptions?.colorScheme ?? preferredScheme)
#else
                .preferredColorScheme(preferredScheme)
#endif
                .tint(KeyalaStyle.teal)
                .task {
#if DEBUG
                    if let screenshotOptions {
                        return
                    }
#endif
                    await store.start()
                }
                .task(id: scenePhase) {
#if DEBUG
                    guard screenshotOptions == nil else { return }
#endif
                    guard scenePhase == .active else { return }
                    await store.restorePushRegistration()
                    while !Task.isCancelled {
                        await store.refresh(polling: true)
                        await store.refreshWidgetSnapshot()
                        do { try await Task.sleep(for: .seconds(5)) }
                        catch { return }
                    }
                }
                .onReceive(NotificationCenter.default.publisher(for: .keyalaAPNSToken)) { note in
                    if let token = note.object as? String { Task { await store.uploadDeviceToken(token) } }
                }
                .onReceive(NotificationCenter.default.publisher(for: .keyalaRequestTapped)) { note in
                    if let id = note.object as? String {
                        store.pendingRequestID = id
                        Task { await store.refresh() }
                    }
                }
                .onReceive(NotificationCenter.default.publisher(for: .keyalaAPNSError)) { note in
                    if let message = note.object as? String { store.infoMessage = "Push registration unavailable: \(message). Foreground refresh still works." }
                }
        }
    }
}

enum KeyalaStyle {
    static let navy = adaptive(dark: 0.09, 0.085, 0.075, light: 250 / 255, 247 / 255, 242 / 255)
    static let panel = adaptive(dark: 0.14, 0.135, 0.12, light: 1, 1, 1)
    static let teal = adaptive(dark: 0.55, 0.76, 0.62, light: 61 / 255, 122 / 255, 87 / 255)
    static let cream = adaptive(dark: 250 / 255, 247 / 255, 242 / 255, light: 31 / 255, 27 / 255, 22 / 255)
    static let muted = adaptive(dark: 0.70, 0.67, 0.62, light: 122 / 255, 114 / 255, 104 / 255)
    static let line = adaptive(dark: 0.24, 0.225, 0.20, light: 236 / 255, 230 / 255, 220 / 255)
    static let codeBackground = adaptive(dark: 0.07, 0.065, 0.055, light: 239 / 255, 234 / 255, 225 / 255)
    static let warning = adaptive(dark: 1, 0.72, 0.40, light: 0.57, 0.30, 0.09)
    static let buttonText = adaptive(dark: 0.08, 0.11, 0.09, light: 1, 1, 1)

    private static func adaptive(dark r: CGFloat, _ g: CGFloat, _ b: CGFloat, light lr: CGFloat, _ lg: CGFloat, _ lb: CGFloat) -> Color {
        Color(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark
                ? UIColor(red: r, green: g, blue: b, alpha: 1)
                : UIColor(red: lr, green: lg, blue: lb, alpha: 1)
        })
    }
}

enum AppearancePreference: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }
    var title: String { rawValue.capitalized }
}

struct AppearancePicker: View {
    @AppStorage("appearance") private var appearance = AppearancePreference.system.rawValue

    var body: some View {
        Picker("Appearance", selection: $appearance) {
            ForEach(AppearancePreference.allCases) { option in
                Text(LocalizedStringKey(option.title)).tag(option.rawValue)
            }
        }
        .pickerStyle(.segmented)
        .accessibilityLabel("Appearance")
    }
}

struct RootView: View {
    @EnvironmentObject private var store: AppStore
    @AppStorage("firstUseGuideCompleted") private var firstUseGuideCompleted = false
    @State private var selection = 0
    @State private var activeSheet: RootSheet?
    private enum RootSheet: Identifiable {
        case report(ReportContext), settings, connect(ConnectEntry), computer
        case enroll(String), webLogin(String), coupon(String)
        var id: String {
            switch self {
            case .report: "report"
            case .settings: "settings"
            case .connect: "connect"
            case .computer: "computer"
            case .enroll(let id): "enroll:" + id
            case .webLogin(let id): "login:" + id
            case .coupon(let code): "coupon:" + code
            }
        }
    }

    var body: some View {
        Group {
            if !firstUseGuideCompleted && !store.demoMode {
                NavigationStack { FirstUseGuideView { firstUseGuideCompleted = true } }
            } else if store.account == nil && !store.demoMode {
                NavigationStack { WelcomeView().toolbar { actions } }
            } else {
                TabView(selection: $selection) {
                    NavigationStack { InboxView().toolbar { actions } }
                        .tabItem { LanguageTabLabel(title: "Inbox", systemImage: "tray") }.badge(store.unreadLabel.map { Text(verbatim: $0) }).tag(0)
                    NavigationStack { GrantsView().toolbar { actions } }
                        .tabItem { LanguageTabLabel(title: "Apps", systemImage: "square.grid.2x2") }.tag(1)
                    NavigationStack { VaultView().toolbar { actions } }
                        .tabItem { LanguageTabLabel(title: "Keys", systemImage: "key.horizontal") }.tag(2)
                    NavigationStack { SettingsView() }
                        .tabItem { LanguageTabLabel(title: "Settings", systemImage: "gearshape") }.tag(3)
                }
            }
        }
        .overlay(alignment: .top) { R6SuccessToast() }
        .background(KeyalaStyle.navy)
        .toolbarBackground(KeyalaStyle.navy, for: .tabBar)
        .toolbarBackground(.visible, for: .tabBar)
        .alert("Keyala", isPresented: $store.showError) {
            Button("Report a problem") { activeSheet = .report(ReportContext(error: store.reportCode)) }
            Button("OK", role: .cancel) { }
        } message: { Text(store.errorMessage) }
        .sheet(item: $activeSheet) { sheet in
            NavigationStack {
                switch sheet {
                case .report(let context): SupportReport(context: context)
                case .settings:
                    SettingsView(presentedInSheet: true).toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { activeSheet = nil } } }
                case .connect(let entry): ConnectAppView(entry: entry)
                case .computer: ComputerKeySetupView()
                case .enroll(let id): EnrollmentView(id: id).id(id)
                case .webLogin(let id): WebLoginApprovalView(id: id).id(id)
                case .coupon(let code): CouponClaimView(code: code).id(code)
                }
            }
        }
        .onOpenURL { url in
            if let destination = WidgetDestination(url: url) {
                activeSheet = nil
                selection = destination == .keys ? 2 : 0
            } else if store.handleOpenURL(url) { presentPendingLink() }
        }
        .onContinueUserActivity(NSUserActivityTypeBrowsingWeb) { activity in
            if let url = activity.webpageURL, store.handleOpenURL(url) { presentPendingLink() }
        }
        .onChange(of: store.linkGeneration) { _, _ in presentPendingLink() }
        .onChange(of: store.pendingCouponCode) { _, code in
            if code == nil, case .coupon = activeSheet { activeSheet = nil }
        }
        .onReceive(NotificationCenter.default.publisher(for: .keyalaAddFromComputer)) { note in
            store.beginComputerKeySetup(returnTo: note.object as? String)
            activeSheet = .computer
        }
        .onReceive(NotificationCenter.default.publisher(for: .keyalaOpenKeys)) { note in store.pendingKeyProvider = note.object as? Provider; selection = 2 }
        .onReceive(NotificationCenter.default.publisher(for: .keyalaConnectApp)) { note in
            guard let entry = note.object as? ConnectEntry else { return }
            activeSheet = .connect(entry)
        }
        .onReceive(NotificationCenter.default.publisher(for: .keyalaSwitchTab)) { note in
            if activeSheet == nil, let tab = note.object as? Int, (0...3).contains(tab) { selection = tab }
        }
        .onReceive(NotificationCenter.default.publisher(for: .keyalaOpenSettings)) { _ in activeSheet = nil; selection = 3 }
        .onChange(of: store.pendingRequestID) { _, id in if id != nil { selection = 0 } }
    }

    private func presentPendingLink() {
        if let id = store.pendingWebLoginID { activeSheet = .webLogin(id) }
        else if let id = store.pendingEnrollmentID { activeSheet = .enroll(id) }
        else if let code = store.pendingCouponCode { activeSheet = .coupon(code) }
        else if store.pendingConnectCode != nil { activeSheet = .connect(.link) }
    }

    @ToolbarContentBuilder private var actions: some ToolbarContent {
        ToolbarItemGroup(placement: .topBarTrailing) {
            if store.account == nil && !store.demoMode {
                Button { activeSheet = .settings } label: { Image(systemName: "gearshape") }.accessibilityLabel("Settings")
            }
        }
    }
}

struct LanguagePicker: View {
    @AppStorage("appLanguage") private var language = AppLanguage.system.rawValue
    var body: some View {
        Picker("Language", selection: $language) {
            ForEach(AppLanguage.allCases) { option in
                Text(option.title).tag(option.rawValue)
            }
        }
        .accessibilityIdentifier("app-language")
    }
}

private struct LanguageNavigationTitle: ViewModifier {
    @Environment(\.locale) private var locale
    let title: String
    func body(content: Content) -> some View { content.navigationTitle(localized(title, locale: locale)) }
}
extension View {
    func localizedNavigationTitle(_ title: String) -> some View { modifier(LanguageNavigationTitle(title: title)) }
}
private struct LanguageTabLabel: View {
    @Environment(\.locale) private var locale
    let title: String
    let systemImage: String
    var body: some View { Label(localized(title, locale: locale), systemImage: systemImage) }
}
