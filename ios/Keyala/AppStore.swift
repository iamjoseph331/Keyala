import Foundation
import SwiftUI
import UserNotifications
import UIKit
import AuthenticationServices
import LocalAuthentication
import CryptoKit
import Security
import WidgetKit

@MainActor final class AppStore: ObservableObject {
    @Published var requests: [RequestRecord] = [] {
        didSet { updateUnread() }
    }
    @Published private(set) var unread = 0
    @Published private(set) var notificationsEnabled: Bool
    private let inboxDefaults: UserDefaults
    private var opened: Set<String> {
        didSet {
            if opened != oldValue { inboxDefaults.set(Array(opened), forKey: "openedRequests") }
        }
    }
    private var previousNewest: String?
    private var lastPendingScan: ContinuousClock.Instant?

    func isUnread(_ request: RequestRecord) -> Bool {
        request.status == "pending" && !opened.contains(request.id)
    }
    var unreadLabel: String? { RequestHistory.unreadLabel(unread) }

    func markOpened(_ id: String) {
        guard requests.contains(where: { $0.id == id && $0.status == "pending" }),
              opened.insert(id).inserted else { return }
        updateUnread()
    }

    private func updateUnread() {
        let pending = Set(requests.filter { $0.status == "pending" }.map(\.id))
        opened.formIntersection(pending)
        let count = pending.count - opened.count
        guard count != unread else { return }
        unread = count
        if notificationsEnabled && !demoMode { setIconCount(unread) }
    }

    private func setIconCount(_ count: Int) {
        UNUserNotificationCenter.current().setBadgeCount(count) { _ in }
    }

    func disableNotifications() {
        notificationsEnabled = false
        inboxDefaults.set(false, forKey: "notificationsEnabled")
        registeredDeviceToken = nil
        APNSDelegate.currentToken = nil
        UIApplication.shared.unregisterForRemoteNotifications()
        UNUserNotificationCenter.current().removeAllDeliveredNotifications()
        setIconCount(0)
    }
    @Published var hasOlderRequests = false
    @Published var isLoadingOlderRequests = false
    @Published var olderRequestsError: String?
    @Published var keys: [KeyRecord] = []
    @Published var providers: [ProviderDefinition] = []
    @Published private(set) var usageConnections: [UsageConnection] = []
    private var usageConnectionRevision = 0
    private var usageConnectionLifecycleRevision = 0
    private var widgetRefresh = WidgetRefreshState()
    @Published private(set) var routingPreferences = RoutingPreferences()
    @Published private(set) var routingPreferencesLoaded = false
    @Published private(set) var updatingRoutingPreferences = false
    private var routingRevision = 0
    @Published var grants: [GrantRecord] = []
    @Published var demoMode: Bool
    @Published var developerOptions: Bool
    @Published var allowLocalHTTP = UserDefaults.standard.bool(forKey: "allowLocalHTTP")
    @Published var serverURL: String
    @Published var email = UserDefaults.standard.string(forKey: "email") ?? "joseph@example.com"
    @Published var connected = false
    @Published var busy = false
    @Published private(set) var isConnectingOpenRouter = false
    @Published var showError = false
    @Published var errorMessage = "" { didSet { reportCode = nil } }
    private(set) var reportCode: String?
    @Published var infoMessage: String? { didSet { infoArea = nil } }
    @Published var infoArea: NoticeArea?
    @Published var successNotice: SuccessNotice?
    @Published var pendingKeyProvider: Provider?
    @Published var pendingConnectCode: String?
    @Published var pendingWebLoginID: String?
    private var pendingWebLoginOrigin: String?
    @Published var pendingEnrollmentID: String?
    @Published var pendingCouponCode: String?
    @Published private(set) var keySetupReturnCode: String?
    @Published private(set) var linkGeneration = 0
    @Published var pendingRequestID: String?
    @Published private(set) var activeRequestReviewID: String?
    @Published private(set) var activeRequestReviewGeneration = 0
    private let vault = SessionVault()
    private var registeredDeviceToken: String?
    private var approvalAuthentication: LAContext?
    private let providerBrowser = ProviderAuthenticationBrowser()
    private let passkeyAuthorization = PasskeyAuthorization()
    @Published private(set) var authenticationMethods: AuthenticationMethods?
    @Published private(set) var passkeys: [PasskeyRecord] = []
    @Published private var session: AuthenticatedSession?
    var account: AccountProfile? { session?.user }
    var supportsPasswordSignIn: Bool {
        authenticationMethods?.supportsPasswordSignIn(on: serverURL) == true
    }
    private var demoLoaded = false
    @Published private(set) var contextGeneration = 0
    private let requestPageSize = 100
    private var requestHistoryCursor = RequestHistoryCursor()
    private var client: APIClient { APIClient(baseURL: serverURL, allowLocalHTTP: allowLocalHTTP, token: session?.sessionToken) }
    private var origin: String {
        guard let url = URL(string: serverURL), let scheme = url.scheme, let host = url.host else { return serverURL }
        let port = url.port.map { ":\($0)" } ?? ""
        return "\(scheme.lowercased())://\(host.lowercased())\(port)"
    }

    init(defaults: UserDefaults = .standard) {
        inboxDefaults = defaults
        opened = Set(defaults.stringArray(forKey: "openedRequests") ?? [])
        notificationsEnabled = defaults.bool(forKey: "notificationsEnabled")
        let preferences = AppPreferences.load(defaults)
        serverURL = preferences.serverURL
        demoMode = preferences.sampleData
        developerOptions = preferences.developerOptions
    }

    func start() async {
        if demoMode { loadDemo(); return }
        session = vault.read(origin: origin)
        if session != nil { await refresh(); await restorePushRegistration() }
        else {
            WidgetSnapshotCache.clear(WidgetSnapshotCache.file)
            WidgetCenter.shared.reloadAllTimelines()
        }
    }
    func saveSettings() {
        UserDefaults.standard.set(demoMode, forKey: "developerSampleData")
        UserDefaults.standard.set(developerOptions, forKey: "developerOptions")
        UserDefaults.standard.set(allowLocalHTTP, forKey: "allowLocalHTTP")
        UserDefaults.standard.set(serverURL, forKey: "serverURL")
        UserDefaults.standard.set(email, forKey: "email")
    }
    func setDemo(_ value: Bool) async {
        signOut()
        demoMode = value; saveSettings()
        if value { demoLoaded = false; loadDemo() }
    }
    func signIn() async {
        let address = email
        await signIn { try await $0.devLogin(email: address) }
    }
    func signInApple(idToken: String) async {
        await signIn { try await $0.appleLogin(idToken: idToken) }
    }
    func loadAuthenticationMethods() async {
        let generation = contextGeneration
        do {
            let methods = try await client.authenticationMethods()
            guard generation == contextGeneration else { return }
            authenticationMethods = methods
        } catch { if generation == contextGeneration { authenticationMethods = nil } }
    }
    private func googleIdentityToken(reauthenticate: Bool = false) async throws -> String {
        func random() throws -> String {
            var bytes = [UInt8](repeating: 0, count: 32)
            guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else { throw APIError.invalidResponse }
            return Data(bytes).base64URL
        }
        let verifier = try random()
        let attempt = try GoogleSignInAttempt(verifier: verifier, state: random(), nonce: random(), challenge: Data(SHA256.hash(data: Data(verifier.utf8))).base64URL)
        let generation = contextGeneration
        let callback = try await providerBrowser.authenticate(url: attempt.authorizationURL(reauthenticate: reauthenticate), callbackScheme: GoogleSignInAttempt.callbackScheme, ephemeral: reauthenticate)
        guard generation == contextGeneration else { throw CancellationError() }
        let token = try await APIClient.exchangeGoogleCode(attempt.code(from: callback), attempt: attempt)
        try attempt.validateNonce(idToken: token)
        return token
    }
    func signInGoogle() async {
        await signIn { api in
            let generation = self.contextGeneration
            let token = try await self.googleIdentityToken()
            guard generation == self.contextGeneration else { throw CancellationError() }
            return try await api.googleLogin(idToken: token)
        }
    }
    func signInPasskey() async {
        let server = serverURL
        await signIn { api in
            let generation = self.contextGeneration
            let challenge = try await api.passkeyOptions()
            guard generation == self.contextGeneration else { throw CancellationError() }
            let credential = try await self.passkeyAuthorization.assert(challenge, serverURL: server)
            guard generation == self.contextGeneration else { throw CancellationError() }
            return try await api.passkeyLogin(PasskeyProof(challengeID: challenge.challengeID, credential: credential))
        }
    }
    func loadPasskeys() async {
        let generation = contextGeneration
        do {
            let records = try await client.passkeys()
            guard generation == contextGeneration else { return }
            passkeys = records
        } catch { if generation == contextGeneration { report(error) } }
    }
    func addPasskey(proof: FreshIdentity) async -> Bool {
        guard !busy, !demoMode, account != nil else { return false }
        let generation = contextGeneration; let api = client; let server = serverURL
        busy = true
        defer { busy = false }
        do {
            let challenge = try await api.passkeyRegistrationOptions(proof: proof)
            guard generation == contextGeneration else { return false }
            let credential = try await passkeyAuthorization.register(challenge, serverURL: server)
            guard generation == contextGeneration else { return false }
            _ = try await api.registerPasskey(PasskeyProof(challengeID: challenge.challengeID, credential: credential))
            guard generation == contextGeneration else { return false }
            await loadPasskeys()
            showSuccess("Passkey added.")
            return true
        } catch { if generation == contextGeneration { reportAuthenticationError(error) }; return false }
    }
    func addPasskeyWithGoogle() async -> Bool {
        guard !busy, !demoMode, account?.authProvider == "google" else { return false }
        let generation = contextGeneration
        busy = true
        defer { busy = false }
        do {
            let token = try await googleIdentityToken(reauthenticate: true)
            guard generation == contextGeneration else { return false }
            busy = false
            return await addPasskey(proof: FreshIdentity(idToken: token))
        } catch { if generation == contextGeneration { reportAuthenticationError(error) }; return false }
    }
    func addPasskeyWithExistingPasskey() async -> Bool {
        guard !busy, !demoMode, account != nil else { return false }
        let generation = contextGeneration; let api = client; let server = serverURL
        busy = true
        defer { busy = false }
        do {
            let challenge = try await api.passkeyOptions()
            guard generation == contextGeneration else { return false }
            let credential = try await passkeyAuthorization.assert(challenge, serverURL: server)
            guard generation == contextGeneration else { return false }
            busy = false
            return await addPasskey(proof: FreshIdentity(passkey: PasskeyProof(challengeID: challenge.challengeID, credential: credential)))
        } catch { if generation == contextGeneration { reportAuthenticationError(error) }; return false }
    }
    func removePasskey(id: String) async {
        guard !busy, !demoMode, account != nil else { return }
        let generation = contextGeneration; let api = client
        busy = true
        defer { busy = false }
        do {
            try await api.removePasskey(id: id)
            guard generation == contextGeneration else { return }
            await loadPasskeys()
        } catch { if generation == contextGeneration { report(error) } }
    }
    func deleteWithGoogle() async {
        guard !busy, !demoMode, account?.authProvider == "google" else { return }
        let generation = contextGeneration
        busy = true
        defer { busy = false }
        do {
            let token = try await googleIdentityToken(reauthenticate: true)
            guard generation == contextGeneration else { return }
            busy = false
            await deleteAccount(AccountDeletionRequest(idToken: token))
        } catch { if generation == contextGeneration { reportAuthenticationError(error) } }
    }
    func deleteWithPasskey() async {
        guard !busy, !demoMode, account != nil else { return }
        let generation = contextGeneration; let api = client; let server = serverURL
        busy = true
        defer { busy = false }
        do {
            let challenge = try await api.passkeyOptions()
            guard generation == contextGeneration else { return }
            let credential = try await passkeyAuthorization.assert(challenge, serverURL: server)
            guard generation == contextGeneration else { return }
            busy = false
            await deleteAccount(AccountDeletionRequest(passkey: PasskeyProof(challengeID: challenge.challengeID, credential: credential)))
        } catch { if generation == contextGeneration { reportAuthenticationError(error) } }
    }
    private func reportAuthenticationError(_ error: Error) {
        if error is CancellationError || (error as? ASAuthorizationError)?.code == .canceled || (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin { return }
        report(error)
    }
    func signInPassword(username: String, password: String) async {
        guard supportsPasswordSignIn else { return }
        // Email passwords yield a web-only session, never an app session.
        guard !username.contains("@") else { reportAuthenticationError(APIError.invalidCredentials); return }
        await signIn { try await $0.passwordLogin(username: username, password: password) }
    }
    private func signIn(using authenticate: (APIClient) async throws -> AuthenticatedSession) async {
        guard !demoMode, !busy else { return }
        signOut(preservePendingCoupon: session == nil)
        let generation = contextGeneration
        let loginOrigin = origin
        busy = true
        defer { busy = false }
        do {
            let result = try await authenticate(client)
            guard generation == contextGeneration, !demoMode, origin == loginOrigin else { return }
            try vault.write(result, origin: loginOrigin)
            session = result
            await refresh()
            await restorePushRegistration()
        }
        catch { if generation == contextGeneration { reportAuthenticationError(error) } }
    }
    func showSuccess(_ message: String) {
        successNotice = SuccessNotice(message: localized(message))
    }
    func showPersistent(_ message: String, area: NoticeArea) {
        infoMessage = localized(message)
        infoArea = area
    }

    func signOut(preservePendingCoupon: Bool = false) {
        providerBrowser.cancel()
        passkeyAuthorization.cancel()
        passkeys = []
        isConnectingOpenRouter = false
        approvalAuthentication?.invalidate()
        approvalAuthentication = nil
        contextGeneration += 1
        opened.removeAll()
        successNotice = nil
        pendingKeyProvider = nil
        infoMessage = nil
        infoArea = nil
        widgetRefresh.invalidate()
        WidgetSnapshotCache.clear(WidgetSnapshotCache.file)
        WidgetCenter.shared.reloadAllTimelines()
        registeredDeviceToken = nil
        try? vault.write(nil, origin: origin)
        session = nil
        if !preservePendingCoupon { pendingCouponCode = nil }
        setActiveRequestReview(nil)
        routingRevision += 1
        routingPreferences = RoutingPreferences()
        routingPreferencesLoaded = false
        updatingRoutingPreferences = false
        connected = false
        resetRequestPaging()
        keys = []; providers = []
        usageConnections = []
        usageConnectionRevision += 1
        grants = []
    }
    func signOutRemotely() async {
        guard !busy, !demoMode, account != nil else { return }
        let generation = contextGeneration; let api = client
        busy = true
        defer { busy = false }
        do {
            try await api.logout()
            guard generation == contextGeneration else { return }
            signOut()
            showSuccess("Signed out.")
        } catch {
            guard generation == contextGeneration else { return }
            if case APIError.unauthorized = error { signOut() }
            else { report(error) }
        }
    }
    func revokeOtherSessions() async {
        guard !busy, !demoMode, account != nil else { return }
        let generation = contextGeneration; let api = client
        busy = true
        defer { busy = false }
        do {
            try await api.revokeOtherSessions()
            guard generation == contextGeneration else { return }
            showSuccess("Other devices signed out.")
        } catch { if generation == contextGeneration { report(error) } }
    }
    func stopAllPermissions() async {
        guard !busy, !demoMode, account != nil else { return }
        let generation = contextGeneration; let api = client
        busy = true
        defer { busy = false }
        do {
            let result = try await api.stopAll()
            guard generation == contextGeneration else { return }
            await refresh()
            guard generation == contextGeneration else { return }
            if result.requestsInFlight > 0 {
                showPersistent("All app permissions stopped. A request already sent to a provider may still finish. Check Activity and provider usage.", area: .account)
            } else { showSuccess("App permissions stopped.") }
        } catch { if generation == contextGeneration { report(error) } }
    }
    func deleteAccount(_ body: AccountDeletionRequest) async {
        guard !busy, !demoMode, account != nil else { return }
        let generation = contextGeneration; let api = client
        busy = true
        defer { busy = false }
        do {
            let result = try await api.deleteAccount(body)
            guard generation == contextGeneration else { return }
            guard result.deleted else { throw APIError.invalidResponse }
            signOut()
            pendingConnectCode = nil; pendingEnrollmentID = nil; pendingRequestID = nil; keySetupReturnCode = nil
            linkGeneration += 1
            if result.appleRevoked == false {
                showPersistent("Account deleted. You can also remove Keyala in iPhone Settings > Apple Account > Sign in with Apple.", area: .account)
            } else { showSuccess("Account deleted.") }
        } catch { if generation == contextGeneration { report(error) } }
    }
    func useServer(_ value: String) {
        let value = value.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            _ = try APIClient(baseURL: value, allowLocalHTTP: allowLocalHTTP, token: nil).resolvedURL(for: "/healthz")
            guard value != serverURL else { return }
            signOut()
            authenticationMethods = nil
            pendingConnectCode = nil
            pendingEnrollmentID = nil
            keySetupReturnCode = nil
            linkGeneration += 1
            pendingRequestID = nil
            serverURL = value
            saveSettings()
            infoMessage = "Server changed. Sign in again to load that server’s account."
        } catch { report(error) }
    }
    func refresh(polling: Bool = false) async {
        if demoMode { if !demoLoaded { loadDemo() }; return }
        guard session != nil else { return }
        let generation = contextGeneration; let api = client
        do {
            async let req = api.requests(limit: requestPageSize)
            async let keyRows = api.keys()
            async let grantRows = api.grants()
            async let providerRows = api.providers()
            let newRequests = try await req
            let headIDs = Set(newRequests.map(\.id))
            var older = requests.filter { $0.status == "pending" && !headIDs.contains($0.id) }
            let recent = polling && lastPendingScan.map { $0.duration(to: .now) < .seconds(30) } == true
            let scan = RequestHistory.needsOlderPending(head: newRequests, pageSize: requestPageSize,
                previousNewest: previousNewest, knownOlder: !older.isEmpty, pollIsRecent: recent)
            if scan, var cursor = newRequests.last?.id {
                older = []
                repeat {
                    let page = try await api.requests(status: "pending", limit: 200, beforeID: cursor)
                    older += page
                    guard page.count == 200, let last = page.last?.id, last != cursor else { break }
                    cursor = last
                } while !Task.isCancelled
            } else if newRequests.count < requestPageSize {
                older = []
            }
            let waiting = newRequests.filter { $0.status == "pending" } + older
            var extra: [RequestRecord] = []
            for id in Set([pendingRequestID, activeRequestReviewID].compactMap { $0 }) where
                !newRequests.contains(where: { $0.id == id }) && !waiting.contains(where: { $0.id == id }) {
                if let record = try? await api.request(id: id) { extra.append(record) }
            }
            let newKeys = try await keyRows; let newGrants = try await grantRows; let newProviders = try await providerRows
            guard generation == contextGeneration, !demoMode, !Task.isCancelled else { return }
            previousNewest = newRequests.first?.id
            if scan { lastPendingScan = .now }
            requestHistoryCursor.refresh(page: newRequests, existingIDs: Set(requests.map(\.id)), pageSize: requestPageSize)
            let pendingIDs = Set(waiting.map(\.id))
            requests = RequestHistory.merging(existing: requests, incoming: newRequests + older + extra)
                .filter { $0.status != "pending" || pendingIDs.contains($0.id) }
            hasOlderRequests = requestHistoryCursor.hasMore
            keys = newKeys; grants = newGrants; providers = newProviders
            connected = true
        } catch {
            guard generation == contextGeneration, !Task.isCancelled else { return }
            if case APIError.unauthorized = error { signOut(preservePendingCoupon: true) }
            // An edge 502/503/504 or a dropped connection on a background poll is retried by the next tick, not shown.
            if polling, APIError.isTransient(error) { connected = false; return }
            report(error)
        }
    }
    func loadRoutingPreferences() async {
        guard account != nil, !demoMode, !updatingRoutingPreferences else { return }
        let generation = contextGeneration, revision = routingRevision, api = client
        do {
            let result = try await api.routingPreferences()
            guard generation == contextGeneration, revision == routingRevision else { return }
            routingPreferences = result; routingPreferencesLoaded = true
        } catch {
            guard generation == contextGeneration, revision == routingRevision else { return }
            routingPreferencesLoaded = false
        }
    }
    func setOpenRouterRouting(_ enabled: Bool) async {
        guard account != nil, !demoMode, routingPreferencesLoaded, !updatingRoutingPreferences else { return }
        routingRevision += 1
        let generation = contextGeneration, revision = routingRevision, api = client
        updatingRoutingPreferences = true
        defer { if generation == contextGeneration, revision == routingRevision { updatingRoutingPreferences = false } }
        do {
            let result = try await api.updateRoutingPreferences(enabled)
            guard generation == contextGeneration, revision == routingRevision else { return }
            routingPreferences = result
        } catch { if generation == contextGeneration, revision == routingRevision { report(error) } }
    }
    func loadOlderRequests() async {
        guard !demoMode, !isLoadingOlderRequests, hasOlderRequests else { return }
        guard let cursor = requestHistoryCursor.beforeID else { hasOlderRequests = false; return }
        let generation = contextGeneration; let api = client
        isLoadingOlderRequests = true; olderRequestsError = nil
        defer { if generation == contextGeneration { isLoadingOlderRequests = false } }
        do {
            let page = try await api.requests(limit: requestPageSize, beforeID: cursor)
            guard generation == contextGeneration, !demoMode, requestHistoryCursor.beforeID == cursor else { return }
            requests = RequestHistory.merging(existing: requests, incoming: page)
            requestHistoryCursor.advance(page: page, from: cursor, pageSize: requestPageSize)
            hasOlderRequests = requestHistoryCursor.hasMore
            if page.count == requestPageSize && requestHistoryCursor.beforeID == cursor {
                olderRequestsError = "The server returned no older requests."
            }
        } catch {
            if generation == contextGeneration { olderRequestsError = error.localizedDescription }
        }
    }
    func decide(_ request: RequestRecord, approve: Bool, policy: Policy = .once, reviewed: Bool = false, confirmed: (String) -> Void = { _ in }) async {
        if demoMode {
            guard let index = requests.firstIndex(where: { $0.id == request.id }) else { return }
            requests[index].status = approve ? "completed" : "denied"
            infoMessage = approve ? "Demo only: request marked approved on this device. No provider call was sent." : "Demo only: request marked denied on this device."
            if approve { requests[index].response = .object(["demo_note": .string("Simulated approval. No provider was contacted."), "choices": .array([.object(["message": .object(["role": .string("assistant"), "content": .string("This is a clearly labeled Keyala demo response.")])])])]) }
            confirmed(requests[index].status)
            return
        }
        guard let current = requests.first(where: { $0.id == request.id }), current.status == "pending" else { return }
        let reviewID = activeRequestReviewID
        let reviewGeneration = activeRequestReviewGeneration
        guard reviewID == nil || reviewID == request.id else { return }
        let coupon = current.coupon ?? request.coupon
        guard !approve || (request.payload != nil && (!current.requiresFullReview || reviewed)) else {
            report(APIError.http(0, localized("Open the complete request and review it before approving."))); return
        }
        guard !approve || !current.isAgent || canReviewAgentRequest(current, at: .now) else { return }
        let generation = contextGeneration; let api = client
        do {
            if approve && UserDefaults.standard.bool(forKey: "requireDeviceAuthentication") {
                guard approvalAuthentication == nil else { return }
                let context = LAContext()
                approvalAuthentication = context
                defer { if approvalAuthentication === context { approvalAuthentication = nil } }
                var authenticationError: NSError?
                guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &authenticationError) else {
                    if let authenticationError { throw authenticationError }
                    throw APIError.http(0, "Device authentication is unavailable. Check the approval setting in Settings.")
                }
                let reason = coupon == nil ? "Confirm this request from \(request.appName) to use your \(request.provider.title) account."
                    : localized("Confirm this sponsored request.")
                let allowed = try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
                guard allowed, generation == contextGeneration, !Task.isCancelled,
                      requests.first(where: { $0.id == request.id })?.status == "pending",
                      reviewID == nil || (activeRequestReviewID == request.id && activeRequestReviewGeneration == reviewGeneration) else { return }
                async let refreshedRequest = api.request(id: request.id)
                async let refreshedGrants = api.grants()
                let (serverRequest, serverGrants) = try await (refreshedRequest, refreshedGrants)
                guard generation == contextGeneration, !Task.isCancelled,
                      reviewID == nil || (activeRequestReviewID == request.id && activeRequestReviewGeneration == reviewGeneration) else { return }
                grants = serverGrants
                requests = RequestHistory.merging(existing: requests, incoming: [serverRequest])
                guard AgentAccessRules.canContinueApprovalAfterAuthentication(
                    reviewed: request,
                    latest: serverRequest,
                    grant: serverGrants.first(where: { $0.id == serverRequest.grantID }),
                    at: .now
                ) else {
                    if serverRequest.status == "pending",
                       serverRequest.payload != request.payload || serverRequest.grantID != request.grantID ||
                       serverRequest.grantKind != request.grantKind || serverRequest.provider != request.provider ||
                       serverRequest.model != request.model || serverRequest.estimatedCostMicrousd != request.estimatedCostMicrousd {
                        report(APIError.http(0, localized("Request changed. Review it again.")))
                    }
                    return
                }
            }
            let funding = requests.first(where: { $0.id == request.id })?.coupon ?? coupon
            guard let latest = requests.first(where: { $0.id == request.id }) else { return }
            guard !approve || !latest.requiresFullReview || reviewed else { return }
            guard !approve || policy.mode != "trust" || latest.allowsTrust else { return }
            guard !approve || !latest.isAgent || canReviewAgentRequest(latest, at: .now) else { return }
            guard reviewID == nil || (activeRequestReviewID == request.id && activeRequestReviewGeneration == reviewGeneration) else { return }
            if approve, let funding, funding.status != .active {
                throw APIError.coupon(APIError.couponMessage(for: "coupon_" + funding.status.rawValue) ?? "This coupon is unavailable for this connection.")
            }
            let detail = try await api.decide(id: request.id, approve: approve, policy: funding == nil ? policy : .once)
            guard generation == contextGeneration else { return }
            requests = RequestHistory.merging(existing: requests, incoming: [detail])
            confirmed(detail.status)
            showSuccess(approve ? "Request approved." : "Request denied.")
            await refresh()
        } catch {
            guard generation == contextGeneration else { return }
            if let error = error as? LAError, [.userCancel, .systemCancel, .appCancel].contains(error.code) { return }
            report(error)
        }
    }
    func loadRequestDetails(id: String) async {
        guard !demoMode else { return }
        let generation = contextGeneration; let api = client
        do {
            let detail = try await api.request(id: id)
            guard generation == contextGeneration, !Task.isCancelled else { return }
            requests = RequestHistory.merging(existing: requests, incoming: [detail])
        } catch { if generation == contextGeneration, !Task.isCancelled { report(error) } }
    }
    func canReviewAgentRequest(_ request: RequestRecord, at date: Date = .now) -> Bool {
        AgentAccessRules.canReview(request, grant: grants.first(where: { $0.id == request.grantID }), at: date)
    }
    func setActiveRequestReview(_ id: String?) {
        activeRequestReviewID = id
        activeRequestReviewGeneration += 1
    }
    private func requireReportContext(_ generation: Int) throws {
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
    }
    func usage(from: String, to: String, provider: Provider? = nil, groupBy: String = "vendor", keyID: String? = nil) async throws -> UsageReport {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let value = try await api.usage(from: from, to: to, provider: provider, groupBy: groupBy, keyID: keyID)
        try requireReportContext(generation); return value
    }
    func refreshWidgetSnapshot() async {
        guard !demoMode, account != nil, !Task.isCancelled,
              let file = WidgetSnapshotCache.file,
              let refresh = widgetRefresh.begin(at: .now, context: contextGeneration) else { return }
        let hasInstalledWidget = await withCheckedContinuation { continuation in
            WidgetCenter.shared.getCurrentConfigurations { result in
                let installed = (try? result.get())?.contains { $0.kind == "KeyalaSpending" || $0.kind == "KeyalaInbox" } ?? false
                continuation.resume(returning: installed)
            }
        }
        guard hasInstalledWidget, !Task.isCancelled,
              widgetRefresh.isCurrent(refresh, context: contextGeneration) else { return }
        let api = client
        let now = Date.now
        let month = UsagePeriod.days(30, now: now)
        let trend = UsagePeriod.days(14, now: now)
        async let spending = api.usage(from: month.from, to: month.to, groupBy: "vendor")
        async let daily = api.usage(from: trend.from, to: trend.to, groupBy: nil)
        async let inbox = api.inboxSummary()
        do {
            let (spending, daily, inbox) = try await (spending, daily, inbox)
            guard !Task.isCancelled, widgetRefresh.isCurrent(refresh, context: contextGeneration),
                  spending.source == "keyala", daily.source == "keyala",
                  spending.period == month, daily.period == trend,
                  let spendingAsOf = widgetDate(spending.generatedAt), let dailyAsOf = widgetDate(daily.generatedAt),
                  let pendingAsOf = widgetDate(inbox.asOf),
                  let breakdown = WidgetSnapshot.breakdown(total: spending.totals.costMicro,
                    groups: spending.groups.compactMap { group in
                        group.id.map { ($0, group.totals.costMicro) }
                    }),
                  spending.groups.allSatisfy({ $0.id != nil }) else { return }
            let snapshot = WidgetSnapshot(spendingAsOf: min(spendingAsOf, dailyAsOf), pendingAsOf: pendingAsOf,
                totalMicro: spending.totals.costMicro, topProvider: breakdown.top, otherCount: breakdown.otherCount,
                otherMicro: breakdown.otherMicro, dailyMicro: daily.series.map { $0.stats.costMicro },
                unmetered: spending.totals.unmetered, uncertain: spending.totals.uncertain,
                pendingCount: inbox.pendingCount, language: AppLanguage.selected.rawValue)
            try WidgetSnapshotCache.write(snapshot, to: file)
            WidgetCenter.shared.reloadAllTimelines()
        } catch {
            // Keep the last successful, complete widget snapshot.
        }
    }

    private func widgetDate(_ timestamp: String) -> Date? {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions.insert(.withFractionalSeconds)
        if let date = formatter.date(from: timestamp) { return date }
        formatter.formatOptions.remove(.withFractionalSeconds)
        return formatter.date(from: timestamp)
    }

    func loadUsageConnections() async throws {
        guard !demoMode, account != nil else { return }
        usageConnectionRevision += 1
        let generation = contextGeneration, revision = usageConnectionRevision
        let result = try await client.usageConnections()
        try requireReportContext(generation)
        guard revision == usageConnectionRevision else { return }
        usageConnections = result
    }
    func enableUsageConnection(keyID: String) async throws {
        try await changeUsageConnection { try await $0.enableUsageConnection(keyID: keyID) }
    }
    func syncUsageConnection(id: String) async throws {
        try await changeUsageConnection { try await $0.syncUsageConnection(id: id) }
    }
    func disconnectUsageConnection(id: String) async throws {
        guard !demoMode, account != nil else { throw APIError.missingSession }
        let generation = contextGeneration
        try await client.disconnectUsageConnection(id: id)
        try requireReportContext(generation)
        usageConnectionRevision += 1
        usageConnectionLifecycleRevision += 1
        usageConnections.removeAll { $0.id == id }
    }
    private func changeUsageConnection(_ operation: (APIClient) async throws -> UsageConnection) async throws {
        guard !demoMode, account != nil else { throw APIError.missingSession }
        let generation = contextGeneration, lifecycle = usageConnectionLifecycleRevision
        let row = try await operation(client)
        try requireReportContext(generation)
        guard lifecycle == usageConnectionLifecycleRevision else {
            try await loadUsageConnections()
            return
        }
        usageConnectionRevision += 1
        if let index = usageConnections.firstIndex(where: { $0.id == row.id }) { usageConnections[index] = row }
        else { usageConnections.append(row) }
    }
    func statementOptions(_ draft: StatementDraft) async throws -> StatementOptions {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let value = try await api.statementOptions(draft); try requireReportContext(generation); return value
    }
    func issueStatement(_ draft: StatementDraft) async throws -> StatementRecord {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let value = try await api.issueStatement(draft); try requireReportContext(generation); return value
    }
    func statements(before: String? = nil) async throws -> StatementPage {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let value = try await api.statements(before: before); try requireReportContext(generation); return value
    }
    func statement(id: String) async throws -> StatementRecord {
        let generation = contextGeneration, api = client
        let value = try await api.statement(id: id); try requireReportContext(generation); return value
    }
    func statementFile(id: String, format: String) async throws -> Data {
        let generation = contextGeneration, api = client
        let metadata = try await api.statement(id: id); try requireReportContext(generation)
        guard let file = metadata.files.first(where: { $0.format == format }) else { throw APIError.invalidResponse }
        let data = try await api.statementFile(id: id, format: format); try requireReportContext(generation)
        let digest = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        guard data.count == file.bytes, digest == file.sha256 else { throw APIError.invalidResponse }
        return data
    }
    func deleteStatement(id: String) async throws {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        try await api.deleteStatement(id: id); try requireReportContext(generation)
    }
    private func acceptKey(_ key: KeyRecord, generation: Int) throws {
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        keys.removeAll { $0.id == key.id }; keys.append(key)
    }
    func updateKey(_ key: KeyRecord, name: String, purpose: String, project: String) async throws {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let updated = try await api.updateKey(id: key.id, name: name, purpose: purpose, project: project)
        try acceptKey(updated, generation: generation)
    }
    func replaceKey(_ key: KeyRecord, secret: String) async throws {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let updated = try await api.replaceKey(id: key.id, secret: secret)
        try acceptKey(updated, generation: generation)
        usageConnectionRevision += 1
        usageConnectionLifecycleRevision += 1
        for index in usageConnections.indices where usageConnections[index].keyID == key.id {
            usageConnections[index].latest = nil
        }
    }
    func checkKey(_ key: KeyRecord) async throws {
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let updated = try await api.checkKey(id: key.id)
        try acceptKey(updated, generation: generation)
    }
    func rebindGrant(_ grant: GrantRecord, keyID: String) async throws {
        guard !(grants.first { $0.id == grant.id } ?? grant).isAgent else { throw APIError.http(409, localized("Revoke this agent connection and pair again to change its key.")) }
        guard !demoMode else { throw APIError.http(0, "Sample data is offline.") }
        let generation = contextGeneration, api = client
        let updated = try await api.rebindGrant(id: grant.id, keyID: keyID)
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        grants.removeAll { $0.id == updated.id }; grants.append(updated)
    }
    func addKey(provider: Provider, value: String, label: String, purpose: String = "", project: String = "") async -> Bool {
        let value = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty else { report(APIError.http(0, "Enter an API key.")); return false }
        if demoMode { infoMessage = "Sample data is offline. Turn it off in Developer options to save a key."; return false }
        let generation = contextGeneration; let api = client
        do { let result = try await api.addKey(provider: provider, value: value, label: label, purpose: purpose, project: project); guard generation == contextGeneration else { return false }; keys.removeAll { $0.id == result.id }; keys.append(result); if result.checked == false { showPersistent("Key saved. The provider could not verify it; check the key’s permissions if requests fail.", area: .keys) } else { showSuccess("Key saved.") }; return true }
        catch { if generation == contextGeneration { report(error) }; return false }
    }
    func connectOpenRouter(limitUSD: Double = 10) async {
        guard !demoMode, session != nil, !isConnectingOpenRouter else { return }
        let generation = contextGeneration; let api = client
        var flowID: String?
        isConnectingOpenRouter = true
        defer { if generation == contextGeneration { isConnectingOpenRouter = false } }
        do {
            let authorization = try await api.startOpenRouter(limitUSD: limitUSD)
            flowID = authorization.flowID
            guard generation == contextGeneration, !Task.isCancelled else {
                _ = try? await api.openRouterFlow(id: authorization.flowID, cancel: true)
                return
            }
            let callbackURL = try api.resolvedURL(for: "/oauth/openrouter/callback")
            let url = try authorization.validatedURL(callbackURL: callbackURL, allowMock: developerOptions)
            let returnedURL = try await providerBrowser.authenticate(url: url)
            guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
            try OpenRouterCallback.validate(returnedURL, expectedFlowID: authorization.flowID)
            let flow = try await api.openRouterFlow(id: authorization.flowID)
            guard flow.flowID == authorization.flowID, flow.provider == .openRouter else { throw APIError.invalidResponse }
            guard flow.status == "saved" else {
                _ = try? await api.openRouterFlow(id: authorization.flowID, cancel: true)
                throw APIError.http(0, flow.status == "exchanging" ? "OpenRouter is still finishing. Refresh Keys before starting another connection." : "OpenRouter was not connected. You can start again when ready.")
            }
            let updated = try await api.keys()
            guard generation == contextGeneration, !Task.isCancelled else { return }
            keys = updated
            guard flow.confirmedKey(in: updated, expectedFlowID: authorization.flowID) != nil else {
                throw APIError.http(0, "OpenRouter finished, but its saved key has since changed. Check Keys before trying again.")
            }
            showSuccess("OpenRouter connected.")
        } catch {
            let cancelled = error is CancellationError || (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin
            let finalFlow: OpenRouterFlow?
            if let flowID { finalFlow = try? await api.openRouterFlow(id: flowID, cancel: true) }
            else { finalFlow = nil }
            guard generation == contextGeneration else { return }
            if cancelled {
                if let updated = try? await api.keys(), generation == contextGeneration { keys = updated }
                guard generation == contextGeneration else { return }
                switch finalFlow?.status {
                case "saved": showSuccess("OpenRouter connected.")
                case "cancelled", "expired", "failed": showPersistent("OpenRouter connection closed. No retry was sent.", area: .keys)
                default: showPersistent("Connection closed. Refresh Keys to check whether it finished before trying again.", area: .keys)
                }
                return
            }
            report(error)
        }
    }
    func removeKey(_ key: KeyRecord) async {
        if demoMode { keys.removeAll { $0.id == key.id }; infoMessage = "Demo key metadata removed from this device."; return }
        let generation = contextGeneration; let api = client
        do {
            try await api.deleteKey(id: key.id)
            guard generation == contextGeneration else { return }
            forgetRemovedKey(key.id)
            showSuccess("Key removed.")
        }
        catch { if generation == contextGeneration { report(error) } }
    }
    private func forgetRemovedKey(_ id: String) {
        keys.removeAll { $0.id == id }
        usageConnectionRevision += 1
        usageConnectionLifecycleRevision += 1
        usageConnections.removeAll { $0.keyID == id }
    }

    func removeProviderKeys(_ selection: ProviderRemoval) async throws {
        let generation = selection.generation
        func checkContext() throws {
            try Task.checkCancellation()
            guard generation == contextGeneration else { throw CancellationError() }
        }
        try checkContext()
        // Empty watchlist entries are local only; any known keys still prevent hiding.
        if selection.keys.isEmpty {
            guard !selection.containsUnexpectedKeys(keys) else { throw ProviderRemovalError.keysChanged }
            return
        }
        let api = client
        let current = demoMode ? keys : try await api.keys()
        try checkContext()
        keys = current
        guard !selection.containsUnexpectedKeys(current) else { throw ProviderRemovalError.keysChanged }
        for key in current where key.provider == selection.provider && key.status == "active" {
            try checkContext()
            if !demoMode { try await api.deleteKey(id: key.id) }
            try checkContext()
            forgetRemovedKey(key.id)
        }
        // This API deletes one key at a time. Keep the provider visible if new keys appeared.
        let remaining = demoMode ? keys : try await api.keys()
        try checkContext()
        keys = remaining
        guard !remaining.contains(where: { $0.provider == selection.provider && $0.status == "active" }) else {
            throw ProviderRemovalError.keysChanged
        }
    }

    func revoke(_ grant: GrantRecord) async -> Bool {
        if demoMode { grants.removeAll { $0.id == grant.id }; infoMessage = "Demo grant revoked on this device only."; return true }
        let generation = contextGeneration; let api = client
        do {
            try await api.revoke(id: grant.id)
            guard generation == contextGeneration else { return false }
            grants.removeAll { $0.id == grant.id }; showSuccess("App disconnected.")
            return true
        } catch { if generation == contextGeneration { report(error) }; return false }
    }
    func update(_ grant: GrantRecord, policy: Policy, expectedGeneration: Int? = nil) async -> Bool {
        if let expectedGeneration, expectedGeneration != contextGeneration { return false }
        guard grant.coupon == nil, grants.first(where: { $0.id == grant.id })?.coupon == nil else { return false }
        guard let current = grants.first(where: { $0.id == grant.id }) else { return false }
        guard policy.mode != "trust" || !current.isAgent else { return false }
        if current.isAgent { guard AgentAccessRules.canChangeAccess(current, at: .now) else { return false } }
        if demoMode { infoMessage = "Demo policy changes are not sent to a server."; return false }
        let generation = contextGeneration; let api = client
        if let expectedGeneration, expectedGeneration != generation { return false }
        do {
            let updated = try await api.updatePolicy(id: grant.id, policy: policy)
            guard generation == contextGeneration else { return false }
            grants = grants.map { $0.id == updated.id ? updated : $0 }
            return true
        } catch { if generation == contextGeneration { report(error) }; return false }
    }
    func connectPreview(code: String) async -> ConnectPreview? {
        if demoMode { return ConnectPreview(app: .init(name: "Sketchpad AI (DEMO)", homepage: nil), vendor: .openAI, suggestedPolicy: nil, origin: "https://example.invalid", requiresAsk: true) }
        let generation = contextGeneration; let api = client
        do {
            let preview = try await api.connectPreview(code: code)
            guard generation == contextGeneration, !Task.isCancelled else { return nil }
            if preview.coupon == nil, let available = preview.keys {
                keys.removeAll { $0.provider == preview.keyProvider }
                keys.append(contentsOf: available)
            }
            return preview
        } catch { if generation == contextGeneration { report(error) }; return nil }
    }
    @discardableResult func acceptPairing(_ value: String) -> Bool {
        guard let code = PairingLink.code(from: value) else { return false }
        if !PairingLink.matchesServer(value, activeServer: origin) {
            errorMessage = "This connection belongs to a different Keyala server. Choose the matching server in Settings > Developer options, then scan again. Your server has not changed."
            showError = true
            return false
        }
        pendingWebLoginID = nil
        pendingEnrollmentID = nil
        pendingCouponCode = nil
        keySetupReturnCode = nil
        pendingConnectCode = code
        linkGeneration += 1
        return true
    }
    @discardableResult func acceptEnrollment(_ value: String) -> Bool {
        guard let id = EnrollmentLink.id(from: value) else { return false }
        guard !demoMode else {
            errorMessage = "Turn off sample data in Developer options before adding a real key."
            showError = true
            return false
        }
        if !PairingLink.matchesServer(value, activeServer: origin) {
            errorMessage = "This key setup belongs to a different Keyala server. Choose the matching server in Settings > Developer options, then scan again. Your server has not changed."
            showError = true
            return false
        }
        pendingWebLoginID = nil
        pendingCouponCode = nil
        if keySetupReturnCode == nil { pendingConnectCode = nil }
        pendingEnrollmentID = id
        linkGeneration += 1
        return true
    }
    @discardableResult func handleOpenURL(_ url: URL) -> Bool {
        if CouponLink.code(from: url.absoluteString) != nil { return acceptCoupon(url.absoluteString) }
        if WebLoginLink.id(from: url.absoluteString) != nil { return acceptWebLogin(url.absoluteString) }
        if EnrollmentLink.id(from: url.absoluteString) != nil { return acceptEnrollment(url.absoluteString) }
        if PairingLink.code(from: url.absoluteString) != nil { return acceptPairing(url.absoluteString) }
        guard url.scheme?.lowercased() == "keyala", url.user == nil, url.password == nil, url.port == nil,
              url.query == nil, url.fragment == nil, url.pathComponents.count == 2,
              url.host?.lowercased() == "requests" else { return false }
        let id = url.lastPathComponent
        guard id.count < 100, id.range(of: "^req_[A-Za-z0-9_-]+$", options: .regularExpression) != nil else { return false }
        pendingRequestID = id
        Task { await refresh() }
        return false
    }

    @discardableResult func acceptWebLogin(_ value: String) -> Bool {
        guard let id = WebLoginLink.id(from: value) else { return false }
        guard !demoMode, PairingLink.matchesServer(value, activeServer: origin) else {
            report(APIError.http(0, "Use the matching Keyala server with sample data turned off before reviewing a web sign-in."))
            return false
        }
        pendingConnectCode = nil; pendingEnrollmentID = nil; pendingCouponCode = nil; keySetupReturnCode = nil
        pendingWebLoginID = id
        pendingWebLoginOrigin = origin
        linkGeneration += 1
        return true
    }

    @discardableResult func acceptCoupon(_ value: String) -> Bool {
        guard let code = CouponLink.code(from: value) else { return false }
        guard !demoMode else {
            report(APIError.coupon("Turn off sample data before opening a coupon."))
            return false
        }
        guard CouponLink.matchesServer(value, activeServer: origin) else {
            report(APIError.coupon("This coupon belongs to a different Keyala server. Choose its server in Settings > Developer options, then open it again."))
            return false
        }
        pendingConnectCode = nil; pendingEnrollmentID = nil; pendingWebLoginID = nil; keySetupReturnCode = nil
        pendingCouponCode = code
        linkGeneration += 1
        return true
    }

    func coupons() async throws -> [Coupon] {
        if demoMode { return [DemoFixtures.coupon] }
        let generation = contextGeneration
        let result = try await client.coupons()
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        return result
    }

    func couponPreview(code: String) async throws -> CouponPreview {
        guard pendingCouponCode == code, !demoMode, account != nil else { throw APIError.missingSession }
        let generation = contextGeneration; let link = linkGeneration
        let result = try await client.couponPreview(code: code)
        guard generation == contextGeneration, link == linkGeneration, pendingCouponCode == code, !Task.isCancelled else { throw CancellationError() }
        return result
    }

    func claimCoupon(code: String, preview: CouponPreview) async throws -> Coupon {
        guard pendingCouponCode == code, !demoMode, account != nil else { throw APIError.missingSession }
        guard preview.coupon == nil, preview.claimable else { throw APIError.invalidResponse }
        let generation = contextGeneration; let link = linkGeneration
        let result = try await client.claimCoupon(code: code)
        guard generation == contextGeneration, link == linkGeneration, pendingCouponCode == code, !Task.isCancelled else { throw CancellationError() }
        guard result.batchID == preview.batchID, result.app.id == preview.app.id else { throw APIError.invalidResponse }
        return result
    }
    func webLoginPreview(id: String) async throws -> WebLoginPreview {
        guard pendingWebLoginID == id, pendingWebLoginOrigin == origin, !demoMode, account != nil else { throw APIError.missingSession }
        let generation = contextGeneration; let api = client
        let preview = try await api.webLoginPreview(id: id)
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        return preview
    }
    private func verifyWebAccess(reason: String, generation: Int) async throws {
        guard UserDefaults.standard.bool(forKey: "requireDeviceAuthentication") else { return }
        guard approvalAuthentication == nil else { throw CancellationError() }
        let context = LAContext(); approvalAuthentication = context
        defer { if approvalAuthentication === context { approvalAuthentication = nil } }
        let allowed = try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
        guard allowed, generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
    }
    func decideWebLogin(id: String, approve: Bool) async throws {
        guard !demoMode, account != nil, pendingWebLoginID == id, pendingWebLoginOrigin == origin else { throw APIError.missingSession }
        let generation = contextGeneration; let api = client
        if approve { try await verifyWebAccess(reason: localized("Approve this browser to sign in to Keyala."), generation: generation) }
        guard generation == contextGeneration, pendingWebLoginID == id, !Task.isCancelled else { throw CancellationError() }
        if approve {
            let preview = try await api.webLoginPreview(id: id)
            guard preview.canApprove else { throw APIError.http(409, "This sign-in is no longer pending. Start again in your browser.") }
        }
        guard generation == contextGeneration, pendingWebLoginID == id, !Task.isCancelled else { throw CancellationError() }
        try await api.decideWebLogin(id: id, approve: approve)
        guard generation == contextGeneration, pendingWebLoginID == id else { throw CancellationError() }
        pendingWebLoginID = nil
    }
    func setWebPassword(_ password: String?) async throws {
        guard !demoMode, account != nil else { throw APIError.missingSession }
        if let password, !(8...200).contains(password.unicodeScalars.count) { throw APIError.http(400, "Use 8 to 200 characters for your web password.") }
        let generation = contextGeneration; let api = client
        try await verifyWebAccess(reason: localized("Confirm this change to your Keyala web password."), generation: generation)
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        try await api.setWebPassword(password)
        guard generation == contextGeneration else { throw CancellationError() }
    }

    func hasWebPassword() async -> Bool? {
        guard !demoMode, account != nil else { return nil }
        return try? await client.hasWebPassword()
    }

    func beginComputerKeySetup(returnTo code: String?) {
        keySetupReturnCode = code.flatMap { PairingLink.code(from: $0) }
        if let keySetupReturnCode { pendingConnectCode = keySetupReturnCode }
    }
    var canResumePairing: Bool { keySetupReturnCode != nil && keySetupReturnCode == pendingConnectCode }
    func resumePairingAfterKeySetup() async {
        guard canResumePairing, let code = keySetupReturnCode else { return }
        let generation = contextGeneration; let link = linkGeneration; let api = client
        do {
            _ = try await api.connectPreview(code: code)
            guard generation == contextGeneration, link == linkGeneration, !Task.isCancelled,
                  canResumePairing, keySetupReturnCode == code else { return }
            _ = acceptPairing(code)
        } catch {
            guard generation == contextGeneration, link == linkGeneration, !Task.isCancelled else { return }
            if case APIError.http(let status, _) = error, [404, 410].contains(status) {
                keySetupReturnCode = nil
                if pendingConnectCode == code { pendingConnectCode = nil }
            }
            report(error)
        }
    }
    var computerSetupURL: URL? { try? client.resolvedURL(for: "/add-key") }
    var serverHost: String {
        guard let url = URL(string: serverURL), let host = url.host else { return serverURL }
        return url.port.map { "\(host):\($0)" } ?? host
    }

    func enrollment(id: String) async throws -> KeyEnrollment {
        guard !demoMode else { throw APIError.missingSession }
        let generation = contextGeneration; let api = client
        let result = try await api.enrollment(id: id)
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        guard result.id == id else { throw APIError.invalidResponse }
        if result.status == "saved" {
            let loadedKeys = try await api.keys()
            guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
            keys = loadedKeys
        }
        return result
    }
    func claimEnrollment(id: String) async throws -> KeyEnrollment {
        guard !demoMode else { throw APIError.missingSession }
        let generation = contextGeneration; let api = client
        _ = try await api.claimEnrollment(id: id)
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        return try await enrollment(id: id)
    }
    func confirmEnrollment(_ enrollment: KeyEnrollment) async throws {
        guard !demoMode, enrollment.canConfirm else { throw APIError.invalidResponse }
        let generation = contextGeneration; let api = client
        let key = try await api.confirmEnrollment(id: enrollment.id)
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        keys.removeAll { $0.id == key.id }; keys.append(key)
        showSuccess("Key saved.")
    }
    func cancelEnrollment(id: String) async throws {
        guard !demoMode else { throw APIError.missingSession }
        let generation = contextGeneration; let api = client
        try await api.cancelEnrollment(id: id)
        guard generation == contextGeneration, !Task.isCancelled else { throw CancellationError() }
        if pendingEnrollmentID == id { pendingEnrollmentID = nil }
    }
    func connectDecision(code: String, approve: Bool, policy: Policy, preview: ConnectPreview, keyID: String? = nil) async -> Bool {
        if approve, let coupon = preview.coupon {
            if let keyID {
                guard preview.alternativeKeys.contains(where: { $0.id == keyID }) else { return false }
            } else if !coupon.canConnect { return false }
        }
        if demoMode {
            infoMessage = "Demo pairing action is local only. No grant token or connection was created."
            return true
        }
        let generation = contextGeneration; let api = client
        do {
            let safePolicy = preview.isAgent || preview.coupon != nil ? Policy.once : policy
            try await api.connectDecision(code: code, approve: approve, policy: safePolicy, billingVendor: keyID == nil ? preview.vendor : preview.keyProvider,
                                          keyID: keyID, couponBatchID: keyID == nil ? preview.coupon?.batchID : nil)
            guard generation == contextGeneration else { return false }
            if approve && preview.isAgent {
                showSuccess(String(format: localized("Connected %@"), preview.clientLabel ?? preview.app.name))
            } else { showSuccess(approve ? "App connected." : "Connection denied.") }
            await refresh()
            return generation == contextGeneration
        } catch {
            if generation == contextGeneration { report(error) }
            return false
        }
    }
    func requestNotifications() async {
        guard !demoMode else { infoMessage = "Turn off sample data to enable live notifications."; return }
        let center = UNUserNotificationCenter.current()
        do {
            let granted = try await center.requestAuthorization(options: [.alert, .badge, .sound])
            guard granted else { showPersistent("Notifications are off. Keyala refreshes requests whenever the app opens.", area: .notifications); return }
            notificationsEnabled = true
            inboxDefaults.set(true, forKey: "notificationsEnabled")
            setIconCount(unread)
            UIApplication.shared.registerForRemoteNotifications()
            showSuccess("Notifications enabled.")
        } catch { report(error) }
    }
    func uploadDeviceToken(_ token: String) async {
        guard notificationsEnabled, !demoMode, session != nil, registeredDeviceToken != token else { return }
        let generation = contextGeneration; let api = client
        // restorePushRegistration retries on the next foreground activation.
        guard (try? await api.registerDevice(token: token)) != nil,
              generation == contextGeneration else { return }
        registeredDeviceToken = token
    }
    func restorePushRegistration() async {
        guard !demoMode, session != nil else { return }
        let generation = contextGeneration
        let settings = await UNUserNotificationCenter.current().notificationSettings()
        guard generation == contextGeneration, !Task.isCancelled else { return }
        let saved = inboxDefaults.object(forKey: "notificationsEnabled") as? Bool
        let authorized = [.authorized, .provisional, .ephemeral].contains(settings.authorizationStatus)
        let enabled = RequestHistory.restoreNotifications(saved: saved, authorized: authorized)
        if saved == nil {
            inboxDefaults.set(enabled, forKey: "notificationsEnabled")
            notificationsEnabled = enabled
        }
        guard enabled else {
            if notificationsEnabled { disableNotifications() }
            return
        }
        setIconCount(unread)
        registeredDeviceToken = nil
        if let token = APNSDelegate.currentToken { await uploadDeviceToken(token) }
        else { UIApplication.shared.registerForRemoteNotifications() }
    }
    private func report(_ error: Error) {
        guard APIError.shouldShowError(error) else { return }
        errorMessage = error.localizedDescription
        switch error {
        case APIError.http(let status, _): reportCode = "http_\(status)"
        case APIError.unauthorized: reportCode = "unauthorized"
        case APIError.invalidResponse: reportCode = "invalid_response"
        case is URLError: reportCode = "network_error"
        default: break
        }
        showError = true
    }
    private func resetRequestPaging() {
        previousNewest = nil
        lastPendingScan = nil
        requests = []
        hasOlderRequests = false
        isLoadingOlderRequests = false
        olderRequestsError = nil
        requestHistoryCursor = RequestHistoryCursor()
    }
    private func loadDemo() {
        guard !demoLoaded else { return }
        demoLoaded = true
        connected = false
        requests = DemoFixtures.requests
        keys = [KeyRecord(id: "demo-key-1", provider: .openAI, label: "Personal", lastFour: "•••• 7K2P"), KeyRecord(id: "demo-key-2", provider: .anthropic, label: "Research", lastFour: "•••• 4M8Q")]
        grants = [GrantRecord(id: "demo-grant-1", appID: "demo-app-1", appName: "Sketchpad AI", provider: .openAI, model: "gpt-4.1-mini", maxRequests: 10, usedRequests: 3, budgetMicrousd: 2_000_000, spentMicrousd: 420_000, reservedMicrousd: 0, expiresAt: "2026-12-01T00:00:00Z", trust: false, alertThresholdMicrousd: nil), GrantRecord(id: "demo-grant-2", appID: "demo-app-2", appName: "Quiet Research", provider: .anthropic, model: "claude-sonnet-4", maxRequests: nil, usedRequests: 18, budgetMicrousd: nil, spentMicrousd: 1_340_000, reservedMicrousd: 0, expiresAt: "2026-12-14T00:00:00Z", trust: true, alertThresholdMicrousd: 500_000)]
        let coupon = DemoFixtures.coupon
        grants.append(GrantRecord(id: "demo-grant-3", appID: coupon.app.id, appName: coupon.app.name, provider: coupon.vendor, model: coupon.models[0], maxRequests: nil, usedRequests: 0, budgetMicrousd: nil, spentMicrousd: 0, reservedMicrousd: 0, expiresAt: "", trust: false, alertThresholdMicrousd: nil, coupon: coupon))
    }

#if DEBUG
    func loadAgentInteractiveFixture() async throws {
        guard Bundle.main.bundleIdentifier == "app.keyala.kfadesignqa" else { throw CancellationError() }
        serverURL = "http://127.0.0.1:18800"
        allowLocalHTTP = true
        demoMode = false
        session = try await client.devLogin(email: "iphone15qa@example.com")
        await refresh()
    }

    func loadAgentDesignFixtures(screen: String) {
        demoMode = true
        demoLoaded = true
        connected = true
        requests = ["pending", "done", "uncertain", "denied", "expired", "failed", "approved", "sending"].map {
            AgentDesignScreenshotFixture.request($0)
        }
        keys = screen == "no-key" ? [] : [KeyRecord(id: "key_kfa_gemini", provider: .gemini, label: "Personal Gemini", lastFour: "1234")]
        let activeGrantState = screen == "grant-access-budget" ? "budget" : (screen == "grant-expiry-guard" ? "expiring" : "active")
        grants = [AgentDesignScreenshotFixture.grant(activeGrantState), AgentDesignScreenshotFixture.grant("ended")]
        successNotice = nil
    }
#endif
}

enum DemoFixtures {
    static let coupon = Coupon(id: "demo-coupon", batchID: "demo-batch", app: .init(id: "demo-app-3", name: "Flashcard Studio", homepage: nil, iconURL: nil), vendor: .openAI, models: ["gpt-4o-mini"], remainingUSD: 0.8587, expiresAt: "2099-12-01T00:00:00.000Z", status: .active)

    static let requests: [RequestRecord] = [
        RequestRecord(id: "demo-req-4822", appID: coupon.app.id, grantKind: "app", appName: coupon.app.name, provider: coupon.vendor, model: coupon.models[0], status: "pending", createdAt: "2026-11-14T08:23:00Z", expiresAt: nil, payload: .object(["messages": .array([.object(["role": .string("system"), "content": .string("Create one practice flashcard.")]), .object(["role": .string("user"), "content": .string("What is a prime number?")])])]), estimatedCostMicrousd: 28, actualCostMicrousd: nil, response: nil, error: nil, isDemo: true, coupon: coupon),
        RequestRecord(id: "demo-req-4821", appID: "demo-app-1", grantKind: "app", appName: "Sketchpad AI", provider: .openAI, model: "gpt-4.1-mini", status: "pending", createdAt: "2026-11-14T08:22:00Z", expiresAt: "2026-11-14T08:23:00Z", payload: .object(["model": .string("gpt-4.1-mini"), "messages": .array([.object(["role": .string("system"), "content": .string("You are a concise design assistant.")]), .object(["role": .string("user"), "content": .string("Suggest three calmer colors for this dashboard: #F05A28, #192B47. Keep the palette accessible and explain your choices.")])]), "max_tokens": .number(240)]), payloadSHA256: nil, estimatedCostMicrousd: 28, reservedCostMicrousd: 28, actualCostMicrousd: nil, response: nil, error: nil, isDemo: true),
        RequestRecord(id: "demo-req-4817", appID: "demo-app-2", grantKind: "app", appName: "Quiet Research", provider: .anthropic, model: "claude-sonnet-4", status: "completed", createdAt: "2026-11-14T07:58:00Z", expiresAt: nil, payload: .object(["model": .string("claude-sonnet-4"), "max_tokens": .number(160), "messages": .array([.object(["role": .string("user"), "content": .string("Summarize the key tradeoffs in this paragraph in two bullets.")])])]), payloadSHA256: nil, estimatedCostMicrousd: 61, reservedCostMicrousd: 61, actualCostMicrousd: 54, response: .object(["content": .array([.object(["type": .string("text"), "text": .string("• Simplicity improves adoption, while explicit permissions add friction.\n• Smaller models cut cost, while larger models may improve quality.")])]), "demo": .bool(true)]), error: nil, isDemo: true)
    ]
}

final class APNSDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    @MainActor static var currentToken: String?
    func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        center.setNotificationCategories([UNNotificationCategory(identifier: "KEYALA_REQUEST", actions: [], intentIdentifiers: [])])
        return true
    }
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        guard response.actionIdentifier == UNNotificationDefaultActionIdentifier,
              let id = response.notification.request.content.userInfo["request_id"] as? String,
              id.range(of: "^req_[A-Za-z0-9_-]{1,96}$", options: .regularExpression) != nil else { return }
        await MainActor.run { NotificationCenter.default.post(name: .keyalaRequestTapped, object: id) }
    }
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        UserDefaults.standard.bool(forKey: "notificationsEnabled") ? [.banner, .sound] : []
    }
    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        let token = deviceToken.map { String(format: "%02.2hhx", $0) }.joined()
        Task { @MainActor in
            Self.currentToken = token
            NotificationCenter.default.post(name: .keyalaAPNSToken, object: token)
        }
    }
    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        NotificationCenter.default.post(name: .keyalaAPNSError, object: error.localizedDescription)
    }
}
extension Notification.Name {
    static let keyalaAddFromComputer = Notification.Name("keyalaAddFromComputer")
    static let keyalaOpenKeys = Notification.Name("keyalaOpenKeys")
    static let keyalaOpenSettings = Notification.Name("keyalaOpenSettings")
    static let keyalaConnectApp = Notification.Name("keyalaConnectApp")
    static let keyalaAPNSToken = Notification.Name("keyalaAPNSToken")
    static let keyalaAPNSError = Notification.Name("keyalaAPNSError")
    static let keyalaRequestTapped = Notification.Name("keyalaRequestTapped")
}

@MainActor private final class ProviderAuthenticationBrowser: NSObject, ASWebAuthenticationPresentationContextProviding {
    private var browserSession: ASWebAuthenticationSession?
    private var completion: CheckedContinuation<URL, Error>?
    private var attemptID: UUID?

    func authenticate(url: URL, callbackScheme: String = "keyala", ephemeral: Bool = false) async throws -> URL {
        guard completion == nil else { throw APIError.http(0, "Finish the current provider connection first.") }
        return try await withCheckedThrowingContinuation { continuation in
            let attempt = UUID()
            attemptID = attempt
            completion = continuation
            let session = ASWebAuthenticationSession(url: url, callbackURLScheme: callbackScheme) { [weak self] url, error in
                Task { @MainActor in
                    if let error { self?.finish(.failure(error), attempt: attempt) }
                    else if let url { self?.finish(.success(url), attempt: attempt) }
                    else { self?.finish(.failure(APIError.invalidResponse), attempt: attempt) }
                }
            }
            session.prefersEphemeralWebBrowserSession = ephemeral
            session.presentationContextProvider = self
            browserSession = session
            if !session.start() { finish(.failure(APIError.http(0, "Open Keyala in the foreground, then try connecting again.")), attempt: attempt) }
        }
    }
    func cancel() {
        guard let attempt = attemptID else { return }
        browserSession?.cancel()
        finish(.failure(CancellationError()), attempt: attempt)
    }
    private func finish(_ result: Result<URL, Error>, attempt: UUID) {
        guard attemptID == attempt, let continuation = completion else { return }
        completion = nil; browserSession = nil; attemptID = nil
        continuation.resume(with: result)
    }
    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
            .filter { $0.activationState == .foregroundActive }
            .flatMap(\.windows).first(where: \.isKeyWindow) ?? ASPresentationAnchor()
    }
}

// Passkey private keys stay with the system credential provider.
@MainActor private final class PasskeyAuthorization: NSObject, ASAuthorizationControllerDelegate, ASAuthorizationControllerPresentationContextProviding {
    private var controller: ASAuthorizationController?
    private var completion: CheckedContinuation<PasskeyCredential, Error>?

    func register(_ options: PasskeyCreationOptions, serverURL: String) async throws -> PasskeyCredential {
        let challenge = try validatedPasskeyData(rpID: options.rpID, challenge: options.challenge, serverURL: serverURL)
        guard let userID = Data(base64URL: options.userID), !userID.isEmpty, userID.count <= 64 else { throw APIError.invalidResponse }
        let provider = ASAuthorizationPlatformPublicKeyCredentialProvider(relyingPartyIdentifier: options.rpID)
        let request = provider.createCredentialRegistrationRequest(challenge: challenge, name: options.userName, userID: userID)
        request.userVerificationPreference = .required
        if #available(iOS 17.4, *) {
            request.excludedCredentials = try options.excludeCredentials.map {
                guard let id = Data(base64URL: $0) else { throw APIError.invalidResponse }
                return ASAuthorizationPlatformPublicKeyCredentialDescriptor(credentialID: id)
            }
        }
        return try await perform(request)
    }
    func assert(_ options: PasskeyRequestOptions, serverURL: String) async throws -> PasskeyCredential {
        let challenge = try validatedPasskeyData(rpID: options.rpID, challenge: options.challenge, serverURL: serverURL)
        let provider = ASAuthorizationPlatformPublicKeyCredentialProvider(relyingPartyIdentifier: options.rpID)
        let request = provider.createCredentialAssertionRequest(challenge: challenge)
        request.userVerificationPreference = .required
        return try await perform(request)
    }
    func perform(_ request: ASAuthorizationRequest) async throws -> PasskeyCredential {
        guard completion == nil else { throw APIError.invalidResponse }
        return try await withCheckedThrowingContinuation { continuation in
            completion = continuation
            let controller = ASAuthorizationController(authorizationRequests: [request])
            self.controller = controller
            controller.delegate = self
            controller.presentationContextProvider = self
            controller.performRequests()
        }
    }
    func cancel() {
        controller?.cancel()
        finish(.failure(CancellationError()))
    }
    private func finish(_ result: Result<PasskeyCredential, Error>) {
        guard let continuation = completion else { return }
        completion = nil; controller = nil
        continuation.resume(with: result)
    }
    func authorizationController(controller: ASAuthorizationController, didCompleteWithAuthorization authorization: ASAuthorization) {
        guard controller === self.controller else { return }
        if let credential = authorization.credential as? ASAuthorizationPlatformPublicKeyCredentialRegistration,
           let attestation = credential.rawAttestationObject {
            finish(.success(PasskeyCredential(id: credential.credentialID.base64URL, response: .init(clientDataJSON: credential.rawClientDataJSON.base64URL, attestationObject: attestation.base64URL))))
        } else if let credential = authorization.credential as? ASAuthorizationPlatformPublicKeyCredentialAssertion {
            finish(.success(PasskeyCredential(id: credential.credentialID.base64URL, response: .init(clientDataJSON: credential.rawClientDataJSON.base64URL, authenticatorData: credential.rawAuthenticatorData.base64URL, signature: credential.signature.base64URL, userHandle: credential.userID.base64URL))))
        } else { finish(.failure(APIError.invalidResponse)) }
    }
    func authorizationController(controller: ASAuthorizationController, didCompleteWithError error: Error) {
        guard controller === self.controller else { return }
        finish(.failure(error))
    }
    func presentationAnchor(for controller: ASAuthorizationController) -> ASPresentationAnchor {
        UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
            .filter { $0.activationState == .foregroundActive }.flatMap(\.windows).first(where: \.isKeyWindow) ?? ASPresentationAnchor()
    }
}
