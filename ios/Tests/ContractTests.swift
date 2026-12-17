import Foundation

@main
enum ContractTests {
    static func main() throws {
        precondition(!APIError.shouldShowError(URLError(.cancelled)))
        precondition(!APIError.shouldShowError(CancellationError()))
        precondition(APIError.shouldShowError(APIError.http(400, "Bad request")))
        precondition(APIError.shouldShowError(URLError(.timedOut)))

        let enabled = try JSONDecoder().decode(AuthenticationMethods.self, from: Data(#"{"google":true,"passkeys":true,"password":true}"#.utf8))
        let disabled = try JSONDecoder().decode(AuthenticationMethods.self, from: Data(#"{"google":true,"passkeys":true,"password":false}"#.utf8))
        let deployed = try JSONDecoder().decode(AuthenticationMethods.self, from: Data(#"{"google":true,"passkeys":true}"#.utf8))
        for server in [AppPreferences.productionURL, AppPreferences.stagingURL, AppPreferences.reviewURL] {
            precondition(enabled.supportsPasswordSignIn(on: server))
            precondition(!disabled.supportsPasswordSignIn(on: server))
            precondition(deployed.supportsPasswordSignIn(on: server))
        }
        precondition(!enabled.supportsPasswordSignIn(on: "https://app.keyala.io.example.org"))
        precondition(!deployed.supportsPasswordSignIn(on: "http://app.keyala.io"))

        let blockedGrant = try JSONDecoder().decode(GrantRecord.self, from: Data(#"{"id":"g","app":{"name":"Test"},"vendor":"openai","policy":{"mode":"ask"},"blocked_30d":{"since":"2026-12-12T01:02:03Z","total":3,"by_reason":{"cost_over_limit":3,"bad":null}}}"#.utf8))
        precondition(blockedGrant.blockedCalls?.since == "2026-12-12T01:02:03Z")
        precondition(blockedGrant.blockedCalls?.total == 3 && blockedGrant.blockedCalls?.byReason["cost_over_limit"] == 3)
        let empty = try JSONDecoder().decode(GrantRecord.BlockedCalls.self, from: Data(#"{"since":"2026-12-12T01:02:03Z","total":0,"by_reason":{}}"#.utf8))
        precondition(empty.total == 0 && blockedGrant.blockedCalls?.byReason.count == 1)
        precondition(GrantRecord.BlockedCalls.label(for: "cost_over_limit") != "cost_over_limit")
        precondition(GrantRecord.BlockedCalls.label(for: "future") == "future")
        var reviewed = try JSONDecoder().decode(RequestRecord.self, from: Data(#"{"id":"r","model":"test","vendor":"openai","created_at":"2026-12-12T01:02:03Z","status":"uncertain","decided_source":"policy","uncertain_reason":"timeout","review":{"verdict":"executed"}}"#.utf8))
        precondition(reviewed.status == "uncertain" && reviewed.recordNotes.count == 3)
        precondition(reviewed.recordNotes.last == localized("Operator review suggests the call ran. The outcome remains uncertain."))
        reviewed.status = "failed"
        reviewed.decidedSource = "unknown"
        precondition(reviewed.recordNotes.isEmpty)

        let reportID = "req_0123456789ABCDEF"
        let support = ReportContext(status: "failed", error: "upstream_error", id: reportID)
        let reportSummary = support.diagnostics(server: AppPreferences.stagingURL, demo: false, device: "Simulator", date: .now)
        precondition(reportSummary.contains("staging") && reportSummary.contains("failed/upstream_error"))
        precondition(support.body(notes: "Retry", diagnostics: nil, includeID: false) == "Retry")
        precondition(support.body(notes: "", diagnostics: nil, includeID: true) == reportID)
        precondition(support.body(notes: "", diagnostics: reportSummary, includeID: false) == reportSummary && !reportSummary.contains(reportID))
        for secret in ["fake-private-prompt", "fake-response", "Authorization: Bearer fake", "KC-fake", "coupon-fake", reportID + "\n"] {
            let unsafe = ReportContext(status: secret, error: "no_key " + secret, id: secret)
            let details = unsafe.diagnostics(server: "https://custom.example/" + secret, demo: false, device: "Simulator", date: .now)
            precondition(unsafe.requestID == nil && details.contains("custom") && details.hasSuffix("general"))
            precondition(!unsafe.body(notes: "", diagnostics: details, includeID: true).contains(secret))
        }
        for authorized in [true, false] {
            precondition(RequestHistory.restoreNotifications(saved: nil, authorized: authorized) == authorized)
            precondition(RequestHistory.restoreNotifications(saved: true, authorized: authorized) == authorized)
            precondition(!RequestHistory.restoreNotifications(saved: false, authorized: authorized))
        }
        let head = [makeRequest(id: "new", status: "pending", createdAt: "2026-12-13T00:00:00Z")]
        func needsScan(_ previous: String?, older: Bool = false, recent: Bool = false, size: Int = 1) -> Bool {
            RequestHistory.needsOlderPending(head: head, pageSize: size, previousNewest: previous,
                                             knownOlder: older, pollIsRecent: recent)
        }
        precondition(needsScan(nil) && needsScan("gap") && !needsScan(nil, size: 2))
        precondition(!needsScan("new") && needsScan("new", older: true))
        precondition(!needsScan("new", older: true, recent: true))
        let edited = { PairingLink.edited($0, server: AppPreferences.productionURL) }
        precondition(edited("KY-ky-ab cd") == "KY-ABCD")
        precondition(edited("KY-keyala://connect/KY-abcd1234") == "KY-ABCD1234")
        precondition(edited("KY-KC-AbCdEfGhIjKlMnOpQrStUv") == "KC-AbCdEfGhIjKlMnOpQrStUv")
        precondition(edited("") == "")
        let foreignCode = AppPreferences.stagingURL + "/connect/KY-ABCD"
        precondition(edited("KY-" + foreignCode) == foreignCode)
        precondition(RequestHistory.unreadLabel(0) == nil && RequestHistory.unreadLabel(99) == "99")
        precondition(RequestHistory.unreadLabel(100) == "99+")
        for state in ["pending", "approved", "sending", "uncertain", "completed", "failed", "denied", "expired"] {
            let terminal = state == "completed" || state == "failed"
            precondition(RequestHistory.shouldReturn(approvedHere: true, status: state, active: true, voiceOver: false) == terminal)
            precondition(!RequestHistory.shouldReturn(approvedHere: false, status: state, active: true, voiceOver: false))
            precondition(!RequestHistory.shouldReturn(approvedHere: true, status: state, active: false, voiceOver: false))
            precondition(!RequestHistory.shouldReturn(approvedHere: true, status: state, active: true, voiceOver: true))
        }
        for code in ["KY-AB12", "KY-AB12CD34"] {
            for input in [code.lowercased(), "keyala://connect/" + code.lowercased(), AppPreferences.productionURL + "/connect/" + code.lowercased()] {
                precondition(PairingLink.code(from: input) == code)
            }
        }
        for code in ["KY-1234567", "KY-123456789", "KY-AB12_CD3", "keyala://connect/KY-AB12CD34/extra"] {
            precondition(PairingLink.code(from: code) == nil)
        }
        let agentPreview = try JSONDecoder().decode(ConnectPreview.self, from: Data(#"{"kind":"agent","client_label":"My computer","app":{"name":"Local agent"},"vendor":"gemini","requires_ask":true}"#.utf8))
        precondition(agentPreview.isAgent && agentPreview.clientLabel == "My computer" && agentPreview.requiresAsk == true)
        precondition(agentPreview.keyProvider == .gemini && agentPreview.vendor.title == "Gemini (Google)")
        for vendor in ["gemini", "future_vendor"] {
            let grants = try JSONDecoder().decode([GrantRecord].self, from: Data("""
            [{"id":"gr_agent","kind":"agent","client_label":"My computer","app":{"id":"app_local_agent","name":"Local agent"},"vendor":"\(vendor)","key":{"id":"key_test","name":"Personal Gemini","vendor":"gemini","last4":"1234","removed":false},"policy":{"mode":"count","remaining_count":3,"expires_at":"2099-01-01T00:00:00Z"}}]
            """.utf8))
            precondition(grants[0].isAgent && grants[0].clientLabel == "My computer" && grants[0].maxRequests == 3)
            precondition(grants[0].provider.title == (vendor == "gemini" ? "Gemini (Google)" : vendor))
            precondition(grants[0].expiresAt == "2099-01-01T00:00:00Z")
            precondition(grants[0].keyLabel?.name == "Personal Gemini" && grants[0].keyLabel?.last4 == "1234")
        }
        let agentExpiry = ISO8601DateFormatter().date(from: "2026-12-13T00:00:00Z")!
        let beforeAgentExpiry = ISO8601DateFormatter().date(from: "2026-12-12T23:59:59Z")!
        let expiredAgentAt = ISO8601DateFormatter().date(from: "2026-12-13T00:00:00Z")!
        let expiringAgent = try JSONDecoder().decode(GrantRecord.self, from: Data("""
        {"id":"gr_agent","kind":"agent","app":{"id":"app_local_agent","name":"Local agent"},"vendor":"gemini","policy":{"mode":"ask","expires_at":"2026-12-13T00:00:00Z"}}
        """.utf8))
        precondition(AgentAccessRules.canChangeAccess(expiringAgent, at: beforeAgentExpiry))
        precondition(!AgentAccessRules.canChangeAccess(expiringAgent, at: agentExpiry))
        precondition(AgentAccessRules.isExpired(expiringAgent, at: expiredAgentAt))
        var countedGrant = expiringAgent
        countedGrant.maxRequests = 7
        countedGrant.budgetMicrousd = nil
        countedGrant.usedRequests = 20
        precondition(countedGrant.accessPolicy.mode == "count" && countedGrant.accessPolicy.remainingCount == 7)
        var budgetGrant = expiringAgent
        budgetGrant.maxRequests = nil
        budgetGrant.budgetMicrousd = 1_250_000
        precondition(budgetGrant.accessPolicy.mode == "budget" && budgetGrant.accessPolicy.remainingUSD == 1.25)
        precondition(expiringAgent.blockedCalls == nil)
        let agentRequest = try JSONDecoder().decode(RequestRecord.self, from: Data("""
        {"id":"req_agent","grant_id":"gr_agent","grant_kind":"agent","app":{"id":"app_local_agent","name":"Local agent"},"vendor":"gemini","model":"gemini-test","status":"pending","created_at":"2026-12-12T00:00:00Z","estimated_usd":0.01,"payload":{"messages":[]},"key":{"id":"key_removed","name":"Personal Gemini","vendor":"gemini","last4":"1234","removed":true}}
        """.utf8))
        precondition(agentRequest.keyLabel?.name == "Personal Gemini" && agentRequest.keyLabel?.last4 == "1234" && agentRequest.keyLabel?.removed == true)
        precondition(AgentAccessRules.canReview(agentRequest, grant: expiringAgent, at: beforeAgentExpiry))
        precondition(!AgentAccessRules.canReview(agentRequest, grant: expiringAgent, at: expiredAgentAt))
        precondition(!AgentAccessRules.canReview(agentRequest, grant: nil, at: beforeAgentExpiry))
        precondition(AgentAccessRules.canContinueApprovalAfterAuthentication(reviewed: agentRequest, latest: agentRequest, grant: expiringAgent, at: beforeAgentExpiry))
        var changedAgentRequest = agentRequest
        changedAgentRequest.payload = .object(["messages": .array([.object(["role": .string("user"), "content": .string("changed after authentication")])])])
        precondition(!AgentAccessRules.canContinueApprovalAfterAuthentication(reviewed: agentRequest, latest: changedAgentRequest, grant: expiringAgent, at: beforeAgentExpiry))
        var changedIdentity = agentRequest
        changedIdentity.grantID = "another-grant"
        var otherGrant = expiringAgent
        otherGrant.id = "another-grant"
        precondition(!AgentAccessRules.canContinueApprovalAfterAuthentication(reviewed: agentRequest, latest: changedIdentity, grant: otherGrant, at: beforeAgentExpiry))
        changedIdentity = agentRequest
        changedIdentity.grantKind = nil
        precondition(!AgentAccessRules.canContinueApprovalAfterAuthentication(reviewed: agentRequest, latest: changedIdentity, grant: expiringAgent, at: beforeAgentExpiry))
        changedIdentity = agentRequest
        changedIdentity.estimatedCostMicrousd += 1
        precondition(!AgentAccessRules.canContinueApprovalAfterAuthentication(reviewed: agentRequest, latest: changedIdentity, grant: expiringAgent, at: beforeAgentExpiry))
        var completedAgentRequest = agentRequest
        completedAgentRequest.status = "completed"
        precondition(!AgentAccessRules.canContinueApprovalAfterAuthentication(reviewed: agentRequest, latest: completedAgentRequest, grant: expiringAgent, at: beforeAgentExpiry))
        precondition(!AgentAccessRules.canContinueApprovalAfterAuthentication(reviewed: agentRequest, latest: agentRequest, grant: nil, at: beforeAgentExpiry))
        precondition(!AgentAccessRules.canReview(agentRequest, grant: GrantRecord(id: "other", appID: "app_local_agent", appName: "Local agent", provider: .gemini, model: "", maxRequests: nil, usedRequests: 0, budgetMicrousd: nil, spentMicrousd: 0, reservedMicrousd: 0, expiresAt: "2099-01-01T00:00:00Z", trust: false, alertThresholdMicrousd: nil), at: beforeAgentExpiry))
        precondition(AgentAccessRules.pairCommand(for: expiringAgent) == "keyala-agent pair --vendor gemini")
        var unsupportedAgent = expiringAgent
        unsupportedAgent.provider = Provider(rawValue: "future_vendor")
        precondition(AgentAccessRules.pairCommand(for: unsupportedAgent) == nil)
        var legacyRequest = try JSONDecoder().decode(RequestRecord.self, from: Data(#"{"id":"req_agent","grant_id":"gr_agent","app":{"id":"app_local_agent","name":"Local agent"},"vendor":"gemini","model":"test-model","status":"pending","created_at":"2026-12-10T00:00:00Z","estimated_usd":0.01}"#.utf8))
        precondition(legacyRequest.grantID == "gr_agent" && legacyRequest.appID == "app_local_agent")
        let loginID = "wl_abcdefghijklmnopqrstuv"
        for host in [AppPreferences.productionURL, AppPreferences.stagingURL] {
            precondition(WebLoginLink.id(from: host + "/login/" + loginID) == loginID)
        }
        precondition(WebLoginLink.id(from: "keyala://login/" + loginID) == loginID)
        precondition(!PairingLink.matchesServer(AppPreferences.stagingURL + "/login/" + loginID, activeServer: AppPreferences.productionURL))
        for link in ["https://evil.invalid/login/" + loginID, "https://app.keyala.io/login/" + loginID + "?token=bad", "https://user@app.keyala.io/login/" + loginID, "https://app.keyala.io/login/short", "keyala://login/" + loginID + "/extra", "keyala://login/%77l_abcdefghijklmnopqrstuv", "keyala://login/" + loginID + "#secret"] {
            precondition(WebLoginLink.id(from: link) == nil, "Reject malformed or untrusted web-login links")
        }
        let pendingLogin = try JSONDecoder().decode(WebLoginPreview.self, from: Data(#"{"user_agent":"Safari","country":"JP","created_at":"2026-11-20T10:00:00Z","expires_at":"2026-11-20T10:05:00Z","status":"pending"}"#.utf8))
        let loginTime = ISO8601DateFormatter().date(from: "2026-11-20T10:04:00Z")!
        precondition(pendingLogin.isPending(at: loginTime))
        precondition(!pendingLogin.isPending(at: loginTime.addingTimeInterval(60)))
        let malformedLogin = try JSONDecoder().decode(WebLoginPreview.self, from: Data(#"{"created_at":"unknown","expires_at":"unknown","status":"pending"}"#.utf8))
        precondition(!malformedLogin.canApprove)
        let preferenceSuite = "keyala-tests-" + UUID().uuidString
        let preferences = UserDefaults(suiteName: preferenceSuite)!
        defer { preferences.removePersistentDomain(forName: preferenceSuite) }
        precondition(AppPreferences.load(preferences).serverURL == AppPreferences.productionURL)
        precondition(!AppPreferences.load(preferences).sampleData && !AppPreferences.load(preferences).developerOptions)
        preferences.set(true, forKey: "demoMode")
        preferences.set("https://localhost:8443", forKey: "serverURL")
        precondition(AppPreferences.load(preferences).serverURL == AppPreferences.productionURL && !AppPreferences.load(preferences).sampleData)
        preferences.set("https://user:secret@example.invalid", forKey: "serverURL")
        precondition(AppPreferences.load(preferences).serverURL == AppPreferences.productionURL)
        preferences.set(AppPreferences.stagingURL, forKey: "serverURL")
        precondition(AppPreferences.load(preferences).serverURL == AppPreferences.stagingURL && AppPreferences.load(preferences).developerOptions)
        for (old, new) in [(AppPreferences.legacyProductionURL, AppPreferences.productionURL), (AppPreferences.legacyStagingURL, AppPreferences.stagingURL)] {
            preferences.set(old, forKey: "serverURL")
            precondition(AppPreferences.load(preferences).serverURL == new)
            precondition(preferences.string(forKey: "serverURL") == new, "Persist the built-in domain cutover")
            precondition(PairingLink.serverURL(from: old + "/connect/KY-4F7Q") == new)
            precondition(PairingLink.code(from: old + "/connect/KY-4F7Q") == "KY-4F7Q")
            precondition(EnrollmentLink.id(from: old + "/enroll/en_abcdefghijklmnopqrstuv") == "en_abcdefghijklmnopqrstuv")
        }
        for host in [AppPreferences.productionURL, AppPreferences.legacyProductionURL] {
            let link = host + "/connect/KY-4F7Q"
            precondition(PairingLink.matchesServer(link, activeServer: AppPreferences.productionURL))
            precondition(PairingLink.matchesServer(link, activeServer: AppPreferences.legacyProductionURL))
            precondition(!PairingLink.matchesServer(link, activeServer: AppPreferences.stagingURL))
            precondition(!PairingLink.matchesServer(link, activeServer: "http://127.0.0.1:8095"))
        }
        for host in [AppPreferences.stagingURL, AppPreferences.legacyStagingURL] {
            precondition(PairingLink.matchesServer(host + "/enroll/en_abcdefghijklmnopqrstuv", activeServer: AppPreferences.stagingURL))
            precondition(!PairingLink.matchesServer(host + "/connect/KY-4F7Q", activeServer: AppPreferences.productionURL))
        }
        preferences.set("https://private.example/api", forKey: "serverURL")
        precondition(AppPreferences.load(preferences).serverURL == "https://private.example/api")
        precondition(preferences.string(forKey: "serverURL") == "https://private.example/api")
        preferences.set(AppPreferences.legacyProductionURL, forKey: "serverURL")
        precondition(!AppPreferences.load(preferences).developerOptions, "Migrated production stays normal production")
        precondition(AppPreferences.builtInURL(for: AppPreferences.productionURL) != AppPreferences.builtInURL(for: AppPreferences.stagingURL))
        precondition(AppPreferences.builtInURL(for: AppPreferences.reviewURL) == AppPreferences.reviewURL)
        precondition(PairingLink.code(from: AppPreferences.reviewURL + "/connect/KY-4F7Q") == "KY-4F7Q")
        precondition(PairingLink.matchesServer(AppPreferences.reviewURL + "/connect/KY-4F7Q", activeServer: AppPreferences.reviewURL))
        precondition(!PairingLink.matchesServer(AppPreferences.reviewURL + "/connect/KY-4F7Q", activeServer: AppPreferences.productionURL))
        precondition(AppPreferences.builtInURL(for: AppPreferences.reviewURL + ".evil") == nil)
        for invalid in ["https://staging.keyala.io.evil", "http://staging.keyala.io", "https://user@staging.keyala.io", "https://staging.keyala.io:443", "https://staging.keyala.io/custom", "https://staging.keyala.io?x=1"] {
            precondition(AppPreferences.builtInURL(for: invalid) == nil)
        }
        preferences.set(true, forKey: "developerSampleData")
        precondition(AppPreferences.load(preferences).sampleData)
        precondition(PairingLink.code(from: "keyala://connect/KY-4F7Q") == "KY-4F7Q")
        precondition(PairingLink.code(from: " ky-4f7q ") == "KY-4F7Q")
        precondition(PairingLink.code(from: AppPreferences.productionURL + "/connect/KY-4F7Q") == "KY-4F7Q")
        precondition(PairingLink.code(from: AppPreferences.stagingURL + "/connect/KY-4F7Q") == "KY-4F7Q")
        precondition(PairingLink.serverURL(from: AppPreferences.stagingURL + "/connect/KY-4F7Q") == AppPreferences.stagingURL)
        for invalid in ["https://example.com/KY-4F7Q", "keyala://connect/KY-4F7Q?server=evil", "keyala://connect/KY-4F7Q#secret", "keyala://user@connect/KY-4F7Q", "keyala://connect:80/KY-4F7Q", "keyala://connect/%4BY-4F7Q", "keyala://connect/KY-4F7Q/", "keyala://requests/KY-4F7Q", "KY-123", "1234", "KY-12345", "sk-secret", AppPreferences.productionURL + "/connect/KY-4F7Q?token=secret", AppPreferences.productionURL + ".evil/connect/KY-4F7Q", AppPreferences.productionURL + "/connect/%4BY-4F7Q", AppPreferences.productionURL + "/enroll/KY-4F7Q"] {
            precondition(PairingLink.code(from: invalid) == nil, "Unsafe pairing input must be rejected")
        }
        precondition(Provider.openAI.keyPlaceholder == "sk-..." && Provider.anthropic.keyPlaceholder == "sk-ant-...")
        let enrollID = "en_abcdefghijklmnopqrstuv"
        precondition(EnrollmentLink.id(from: "keyala://enroll/" + enrollID) == enrollID)
        precondition(EnrollmentLink.id(from: AppPreferences.productionURL + "/enroll/" + enrollID) == enrollID)
        precondition(EnrollmentLink.id(from: AppPreferences.stagingURL + "/enroll/" + enrollID) == enrollID)
        for invalid in ["en_abcdefghijklmnopqrstuv", "keyala://enroll/en_short", "keyala://enroll/" + enrollID + "/", "keyala://enroll/" + enrollID + "?key=secret", "keyala://enroll/" + enrollID + "#secret", "keyala://user@enroll/" + enrollID, "keyala://enroll:80/" + enrollID, "keyala://connect/" + enrollID, AppPreferences.productionURL + "/enroll/%65n_abcdefghijklmnopqrstuv", AppPreferences.productionURL + ".evil/enroll/" + enrollID, "http://masterkey-prod-vkgm.onrender.com/enroll/" + enrollID] {
            precondition(EnrollmentLink.id(from: invalid) == nil, "Unsafe enrollment input must be rejected")
        }
        let decoder = JSONDecoder()
        let enrolled = try decoder.decode(KeyEnrollment.self, from: Data(#"{"id":"en_abcdefghijklmnopqrstuv","vendor":"openai","status":"submitted","last4":"A123","current_last4":"B456","expires_at":"2099-01-01T00:00:00.000Z"}"#.utf8))
        precondition(enrolled.canConfirm && !enrolled.canClaim && !enrolled.shouldPoll && enrolled.currentLast4 == "B456")
        let awaiting = try decoder.decode(KeyEnrollment.self, from: Data(#"{"id":"en_abcdefghijklmnopqrstuv","vendor":"anthropic","status":"claimed","last4":null,"expires_at":"2099-01-01T00:00:00Z"}"#.utf8))
        precondition(awaiting.shouldPoll && !awaiting.canConfirm && !awaiting.canClaim)
        let expiredEnrollment = try decoder.decode(KeyEnrollment.self, from: Data(#"{"id":"en_abcdefghijklmnopqrstuv","vendor":"openai","status":"submitted","last4":"A123","expires_at":"2000-01-01T00:00:00Z"}"#.utf8))
        precondition(expiredEnrollment.isExpired && !expiredEnrollment.canConfirm)
        let invalidEnrollment = try decoder.decode(KeyEnrollment.self, from: Data(#"{"id":"en_abcdefghijklmnopqrstuv","vendor":"openai","status":"submitted","last4":null,"expires_at":"2099-01-01T00:00:00Z"}"#.utf8))
        precondition(!invalidEnrollment.canConfirm)
        let login = try decoder.decode(AuthenticatedSession.self, from: Data(#"{"session_token":"keyala_sess_test","user":{"id":"usr_test","email":"preview@example.invalid"}}"#.utf8))
        let passkeyChallenge = Data(repeating: 42, count: 32).base64URL
        precondition(Data(base64URL: passkeyChallenge) == Data(repeating: 42, count: 32))
        for invalid in ["", "ab+_", "ab==", "a", "Zh"] { precondition(Data(base64URL: invalid) == nil) }
        let validPasskeyChallenge = try validatedPasskeyData(rpID: "app.keyala.io", challenge: passkeyChallenge, serverURL: "https://app.keyala.io")
        precondition(validPasskeyChallenge.count == 32)
        for (rp, challenge, server) in [
            ("keyala.io", passkeyChallenge, "https://app.keyala.io"),
            ("staging.keyala.io", passkeyChallenge, "https://app.keyala.io"),
            ("app.keyala.io", passkeyChallenge, "http://app.keyala.io"),
            ("app.keyala.io", "AA", "https://app.keyala.io"),
            ("app.keyala.io", passkeyChallenge, "https://user@app.keyala.io")
        ] {
            do { _ = try validatedPasskeyData(rpID: rp, challenge: challenge, serverURL: server); preconditionFailure("Untrusted RP or malformed challenge accepted") }
            catch APIError.invalidResponse { }
        }
        let credential = PasskeyCredential(id: "dGVzdA", response: .init(clientDataJSON: "e30", authenticatorData: "AA", signature: "AA", userHandle: "dXNlcg"))
        let credentialJSON = try JSONSerialization.jsonObject(with: JSONEncoder().encode(PasskeyProof(challengeID: "pkc_test", credential: credential))) as! [String: Any]
        precondition(credentialJSON["credential_id"] as? String == "dGVzdA" && credentialJSON["challenge_id"] as? String == "pkc_test")
        precondition(credentialJSON["user_handle"] as? String == "dXNlcg" && credentialJSON["attestation_object"] == nil && credentialJSON["credential"] == nil)
        let creationOptions = try decoder.decode(PasskeyCreationOptions.self, from: Data(#"{"challenge_id":"pkc_test","challenge":"dGVzdA","rp_id":"app.keyala.io","user_id":"dXNlcg","user_name":"test@example.invalid","exclude_credentials":["dGVzdA"],"expires_at":"2099-01-01T00:00:00Z"}"#.utf8))
        precondition(creationOptions.rpID == "app.keyala.io" && creationOptions.excludeCredentials == ["dGVzdA"])
        let assertionOptions = try decoder.decode(PasskeyRequestOptions.self, from: Data(#"{"challenge_id":"pkc_test","challenge":"dGVzdA","rp_id":"app.keyala.io","expires_at":"2099-01-01T00:00:00Z"}"#.utf8))
        precondition(assertionOptions.challengeID == "pkc_test")
        let attempt = GoogleSignInAttempt(verifier: "verifier", state: "expected-state", nonce: "expected-nonce", challenge: "challenge")
        let googleURL = URLComponents(url: attempt.authorizationURL(reauthenticate: true), resolvingAgainstBaseURL: false)!
        precondition(googleURL.host == "accounts.google.com" && googleURL.queryItems!.contains(URLQueryItem(name: "max_age", value: "0")))
        let goodCallback = GoogleSignInAttempt.redirectURI + "?state=expected-state&code=test-code"
        let googleCode = try attempt.code(from: URL(string: goodCallback)!)
        precondition(googleCode == "test-code")
        for callback in [goodCallback.replacingOccurrences(of: "expected-state", with: "wrong-state"), goodCallback + "&code=second", "keyala:/oauthredirect?state=expected-state&code=test-code", GoogleSignInAttempt.callbackScheme + "://evil/oauthredirect?state=expected-state&code=test-code"] {
            do { _ = try attempt.code(from: URL(string: callback)!); preconditionFailure("OAuth callback must match scheme, path, state and unique fields") } catch APIError.invalidResponse { }
        }
        func idToken(nonce: String) throws -> String {
            "e30." + (try JSONSerialization.data(withJSONObject: ["nonce": nonce, "aud": GoogleSignInAttempt.clientID])).base64URL + ".signature"
        }
        try attempt.validateNonce(idToken: idToken(nonce: "expected-nonce"))
        do { try attempt.validateNonce(idToken: idToken(nonce: "wrong-nonce")); preconditionFailure("ID token nonce must match OAuth attempt") } catch APIError.invalidResponse { }
        let passkeyDeletion = try JSONSerialization.jsonObject(with: JSONEncoder().encode(AccountDeletionRequest(passkey: PasskeyProof(challengeID: "pkc_test", credential: credential)))) as! [String: Any]
        precondition((passkeyDeletion["passkey"] as! [String: Any])["credential_id"] as? String == "dGVzdA")
        let googleAccount = try decoder.decode(AccountProfile.self, from: Data(#"{"id":"usr_google","email":"test@example.invalid","auth_provider":"google"}"#.utf8))
        precondition(googleAccount.authProvider == "google")
        let accountWithProvider = try decoder.decode(AccountProfile.self, from: Data(#"{"id":"usr_apple","email":"relay@example.invalid","auth_provider":"apple"}"#.utf8))
        precondition(accountWithProvider.authProvider == "apple")
        let deletion = AccountDeletionRequest(idToken: "test-fresh-identity", authorizationCode: "test-authorization-code")
        let deletionJSON = try JSONSerialization.jsonObject(with: JSONEncoder().encode(deletion)) as! [String: Any]
        precondition(deletionJSON["confirm"] as? String == "DELETE")
        precondition(deletionJSON["id_token"] as? String == "test-fresh-identity")
        precondition(deletionJSON["authorization_code"] as? String == "test-authorization-code")
        precondition(deletionJSON["password"] == nil && deletionJSON["email"] == nil)
        let stopped = try decoder.decode(StopAllResult.self, from: Data(#"{"requests_in_flight":1,"grants_revoked":2,"requests_denied":3}"#.utf8))
        precondition(stopped.requestsInFlight == 1)
        let deleted = try decoder.decode(AccountDeletionResult.self, from: Data(#"{"deleted":true,"apple_revoked":false}"#.utf8))
        precondition(deleted.deleted && deleted.appleRevoked == false)
        let restored = try decoder.decode(AuthenticatedSession.self, from: JSONEncoder().encode(login))
        precondition(restored.user.id == "usr_test" && restored.user.displayEmail == "preview@example.invalid")
        precondition(AccountProfile(id: "usr_apple", email: "placeholder@apple.invalid").displayEmail == nil)
        let routerKey = try decoder.decode(KeyRecord.self, from: Data(#"{"id":"key_router","name":"Router","vendor":"openrouter","last4":"O123","created_at":"2026-11-18T00:00:00Z"}"#.utf8))
        precondition(routerKey.provider == .openRouter && routerKey.provider.title == "OpenRouter")
        let unknownProvider = try decoder.decode(Provider.self, from: Data(#""future-provider""#.utf8))
        precondition(unknownProvider.rawValue == "future-provider")
        let otherRouterKey = try decoder.decode(KeyRecord.self, from: Data(#"{"id":"key_router_other","name":"Other","vendor":"openrouter","last4":"O123"}"#.utf8))
        precondition(routerKey.id != otherRouterKey.id, "Same provider and last4 are not key identity")
        precondition(Provider.openRouter.keyPlaceholder == "sk-or-v1-...")
        let callbackURL = URL(string: "https://staging.keyala.io/oauth/openrouter/callback")!
        let oauthState = String(repeating: "a", count: 22)
        let oauthFlowID = "of_" + String(repeating: "c", count: 22)
        var authURL = URLComponents(string: "https://openrouter.ai/auth")!
        authURL.queryItems = [URLQueryItem(name: "callback_url", value: callbackURL.absoluteString), URLQueryItem(name: "state", value: oauthState), URLQueryItem(name: "code_challenge", value: String(repeating: "b", count: 43)), URLQueryItem(name: "code_challenge_method", value: "S256")]
        func authorization(_ url: URL) throws -> OpenRouterAuthorization {
            try decoder.decode(OpenRouterAuthorization.self, from: JSONSerialization.data(withJSONObject: ["flow_id": oauthFlowID, "auth_url": url.absoluteString, "expires_at": "2099-01-01T00:00:00Z"]))
        }
        let validatedAuthorization = try authorization(authURL.url!).validatedURL(callbackURL: callbackURL, allowMock: false)
        precondition(validatedAuthorization == authURL.url!)
        var wrongCallback = authURL
        wrongCallback.queryItems = authURL.queryItems!.map { $0.name == "callback_url" ? URLQueryItem(name: "callback_url", value: "https://evil.example/oauth/openrouter/callback") : $0 }
        for url in [URL(string: "https://evil.example/auth?state=" + oauthState)!, wrongCallback.url!, URL(string: "http://openrouter.ai/auth?state=" + oauthState)!] {
            do { _ = try authorization(url).validatedURL(callbackURL: callbackURL, allowMock: false); preconditionFailure("Untrusted provider sign-in URLs must fail closed") } catch APIError.invalidResponse { }
        }
        let mockURL = URL(string: "http://127.0.0.1:8093/oauth/openrouter/mock?state=" + oauthState)!
        let mockCallback = URL(string: "http://127.0.0.1:8093/oauth/openrouter/callback")!
        let validatedMock = try authorization(mockURL).validatedURL(callbackURL: mockCallback, allowMock: true)
        precondition(validatedMock == mockURL)
        do { _ = try authorization(mockURL).validatedURL(callbackURL: mockCallback, allowMock: false); preconditionFailure("Mock consent requires explicit developer options") } catch APIError.invalidResponse { }
        try OpenRouterCallback.validate(URL(string: "keyala://oauth/openrouter?status=ok&flow=" + oauthFlowID)!, expectedFlowID: oauthFlowID)
        try OpenRouterCallback.validate(URL(string: "keyala://oauth/openrouter?status=error&reason=cancelled")!, expectedFlowID: oauthFlowID)
        for callback in ["keyala://oauth/openrouter?status=ok&status=error", "keyala://oauth/openrouter?status=ok&flow=wrong", "keyala://oauth/openrouter?status=ok", "keyala://oauth/openrouter?status=ok&api_key=secret", "keyala://evil/openrouter?status=ok", "https://oauth/openrouter?status=ok"] {
            do { try OpenRouterCallback.validate(URL(string: callback)!, expectedFlowID: oauthFlowID); preconditionFailure("Untrusted provider callbacks must be rejected") } catch APIError.invalidResponse { }
        }
        let savedFlow = try decoder.decode(OpenRouterFlow.self, from: JSONSerialization.data(withJSONObject: ["flow_id": oauthFlowID, "provider": "openrouter", "status": "saved", "last4": "O123", "key_id": "key_router"]))
        precondition(savedFlow.confirmedKey(in: [routerKey], expectedFlowID: oauthFlowID)?.lastFour == "O123")
        precondition(savedFlow.confirmedKey(in: [routerKey], expectedFlowID: "of_other") == nil)
        precondition(savedFlow.confirmedKey(in: [], expectedFlowID: oauthFlowID) == nil)
        precondition(savedFlow.confirmedKey(in: [otherRouterKey], expectedFlowID: oauthFlowID) == nil, "Matching last4 must never confirm another key")
        let pendingFlow = try decoder.decode(OpenRouterFlow.self, from: JSONSerialization.data(withJSONObject: ["flow_id": oauthFlowID, "provider": "openrouter", "status": "pending", "last4": "O123"]))
        precondition(pendingFlow.confirmedKey(in: [routerKey], expectedFlowID: oauthFlowID) == nil, "An existing key cannot confirm a pending authorization")
        var shortcut = makeRequest(id: "req_shortcut", status: "pending", createdAt: "2026-11-18T00:00:00Z", payload: .object(["messages": .array([.object(["role": .string("user"), "content": .string("繁體中文と日本語")])])]))
        shortcut.grantKind = "app"
        shortcut.estimatedCostMicrousd = 50_000
        precondition(shortcut.canApproveWithSwipe && shortcut.readableMessages.first?.text == "繁體中文と日本語")
        var grok = shortcut
        grok.provider = Provider(rawValue: "xai")
        grok.payload = .object(["instructions": .string("Translate"), "input": .string("Hello")])
        precondition(grok.readableMessages.map(\.text) == ["Translate", "Hello"])
        grok.payload = .object(["input": .array([.object(["role": .string("user"), "content": .string("Hi")])])])
        precondition(grok.readableMessages.first?.text == "Hi")
        grok.response = .object(["output": .array([.object(["content": .array([.object(["type": .string("output_text"), "text": .string("你好")])])])])])
        precondition(grok.xaiAnswer == "你好")
        grok.response = .object(["output": .array([.object(["type": .string("reasoning")])])])
        precondition(grok.xaiAnswer == nil)
        shortcut.estimatedCostMicrousd = 50_001
        precondition(!shortcut.canApproveWithSwipe)
        shortcut.estimatedCostMicrousd = -1
        precondition(!shortcut.canApproveWithSwipe)
        shortcut.estimatedCostMicrousd = 28; shortcut.payload = nil
        precondition(!shortcut.canApproveWithSwipe)
        for kind in ["agent", "app", "unknown", ""] {
            let data = Data("""
            {"id":"req_agent","grant_id":"unloaded_grant","grant_kind":"\(kind)","client_label":"My computer","app":{"id":"app_local_agent","name":"Local agent"},"vendor":"openai","model":"test-model","status":"pending","created_at":"2026-12-10T00:00:00Z","estimated_usd":0.01,"payload":{"messages":[]}}
            """.utf8)
            let record = try decoder.decode(RequestRecord.self, from: data)
            precondition(record.isAgent == (kind == "agent"))
            precondition(record.allowsTrust == (kind == "app"))
            precondition(record.canApproveWithSwipe == (kind == "app"))
            precondition(record.requiresFullReview == (kind != "app"))
            let encoded = try JSONSerialization.jsonObject(with: JSONEncoder().encode(record)) as! [String: Any]
            precondition(encoded["grant_kind"] as? String == kind && encoded["client_label"] as? String == "My computer")
            let merged = RequestHistory.merging(existing: [], incoming: [record]).first!
            precondition(merged.isAgent == record.isAgent && merged.clientLabel == "My computer")
        }
        legacyRequest.payload = .object(["messages": .array([])])
        precondition(!legacyRequest.allowsTrust && !legacyRequest.canApproveWithSwipe && legacyRequest.requiresFullReview, "Missing metadata must not enable trust or swipe")
        let browserPreview = try decoder.decode(ConnectPreview.self, from: Data(#"{"app":{"name":"Resume Tailor"},"vendor":"openai","origin":"https://example.invalid:8443","requires_ask":true}"#.utf8))
        precondition(browserPreview.sourceHost == "example.invalid:8443" && browserPreview.requiresAsk == true)
        let serverPreview = try decoder.decode(ConnectPreview.self, from: Data(#"{"app":{"name":"Example app"},"vendor":"anthropic","origin":null,"requires_ask":false}"#.utf8))
        precondition(serverPreview.sourceHost == nil && serverPreview.requiresAsk == false)
        let summary = #"{"id":"req-1","grant_id":"grant-1","app":{"id":"app-1","name":"Sketchpad"},"vendor":"openai","model":"gpt-4.1-mini","endpoint":"/v1/openai/chat/completions","status":"pending","estimated_usd":0.000028,"actual_usd":null,"created_at":"2026-11-14T08:22:00Z"}"#.data(using: .utf8)!
        let request = try decoder.decode(RequestRecord.self, from: summary)
        precondition(request.status == "pending" && request.payload == nil)
        precondition(request.estimatedCostMicrousd == 28)

        let detail = #"{"id":"req-1","grant_id":"grant-1","app":{"id":"app-1","name":"Sketchpad"},"vendor":"openai","model":"gpt-4.1-mini","status":"uncertain","estimated_usd":0.000028,"actual_usd":null,"created_at":"2026-11-14T08:22:00Z","payload":{"messages":[{"role":"user","content":"inspect exactly"}]}}"#.data(using: .utf8)!
        let full = try decoder.decode(RequestRecord.self, from: detail)
        precondition(full.status == "uncertain" && full.payload?.prettyPrinted.contains("inspect exactly") == true)
        let precisePayload = try decoder.decode(JSONValue.self, from: Data(#"{"seed":9007199254740993,"prompt":"繁體中文と日本語"}"#.utf8))
        precondition(precisePayload.prettyPrinted.contains("9007199254740993"))
        precondition(precisePayload.prettyPrinted.contains("繁體中文と日本語"))
        let oversizedCost = Data(String(decoding: summary, as: UTF8.self).replacingOccurrences(of: "0.000028", with: "9223372036854.7758").utf8)
        do {
            _ = try decoder.decode(RequestRecord.self, from: oversizedCost)
            preconditionFailure("Out-of-range costs must fail decoding without trapping.")
        } catch is DecodingError { }

        let key = try decoder.decode(KeyRecord.self, from: #"{"id":"key_anthropic","name":"Research","vendor":"anthropic","last4":"A123","created_at":"2026-11-14T00:00:00Z"}"#.data(using: .utf8)!)
        precondition(key.provider == .anthropic && key.lastFour == "A123")


        let uncheckedKey = try decoder.decode(KeyRecord.self, from: Data(#"{"id":"key_openai","name":"Work","vendor":"openai","last4":"ABCD","check":{"result":"unreachable","endpoint":"/v1/models","checked_at":"2026-12-06T00:00:00Z"}}"#.utf8))
        precondition(uncheckedKey.checked == false)

        let grant = try decoder.decode(GrantRecord.self, from: #"{"id":"grant-1","app":{"id":"app-1","name":"Sketchpad"},"vendor":"openai","policy":{"mode":"count","remaining_count":7,"expires_at":"2026-12-01T00:00:00Z"},"created_at":"2026-11-14T00:00:00Z","spent_usd":0.42,"request_count":3}"#.data(using: .utf8)!)
        precondition(grant.maxRequests == 7 && grant.expiresAt == "2026-12-01T00:00:00Z")

        let couponCode = "KC-aBcdEFghijKLmnOpQrS_0-"
        let couponPath = "/coupon/" + couponCode
        for link in [couponCode, " \(couponCode)\n", "keyala://coupon/" + couponCode, AppPreferences.stagingURL + couponPath] {
            precondition(CouponLink.code(from: link) == couponCode)
        }
        for invalid in ["kc-" + String(couponCode.dropFirst(3)), "KC-short", "keyala://coupon:443/" + couponCode, AppPreferences.stagingURL + couponPath + "/", AppPreferences.stagingURL + couponPath + "?track=1", AppPreferences.stagingURL + couponPath + "#extra", AppPreferences.stagingURL + "/coupon/%4BC-" + couponCode.dropFirst(3), "https://user@staging.keyala.io" + couponPath, "http://staging.keyala.io" + couponPath, "keyala://connect/" + couponCode] {
            precondition(CouponLink.code(from: invalid) == nil, "Malformed coupon links must be rejected.")
        }
        precondition(CouponLink.matchesServer(AppPreferences.stagingURL + couponPath, activeServer: AppPreferences.stagingURL))
        precondition(CouponLink.matchesServer("https://custom.example:8443" + couponPath, activeServer: "https://custom.example:8443"))
        for foreignServer in [AppPreferences.productionURL, AppPreferences.legacyStagingURL, "https://staging.keyala.io.evil", "https://staging.keyala.io:8443"] {
            precondition(!CouponLink.matchesServer(foreignServer + couponPath, activeServer: AppPreferences.stagingURL))
        }
        let catalogURL = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../Keyala/Localizable.xcstrings")
        let catalog = try JSONSerialization.jsonObject(with: Data(contentsOf: catalogURL)) as! [String: Any]
        let copy = catalog["strings"] as! [String: [String: Any]]
        for key in ["Only in %@", "Sponsored by %@", "Valid for %lld days after claim", "Flip to see how it works", "Back to coupon details", "Used up or expired? Calls stop. Your own key is never used instead."] {
            let translations = copy[key]?["localizations"] as? [String: [String: Any]]
            for locale in ["en", "zh-Hant", "ja"] {
                let unit = translations?[locale]?["stringUnit"] as? [String: String]
                precondition(unit?["state"] == "translated" && unit?["value"]?.isEmpty == false, "Missing coupon copy: \(locale) / \(key)")
                for placeholder in ["%@", "%lld"] where key.contains(placeholder) {
                    precondition(unit?["value"]?.components(separatedBy: placeholder).count == 2, "Coupon interpolation must survive translation")
                }
            }
        }
        let couponJSON = #"{"id":"c_1","batch_id":"b_1","app":{"id":"app-1","name":"Sketchpad","homepage":null,"icon_url":null},"vendor":"openai","models":["gpt-4.1-mini"],"remaining_usd":0.8587,"expires_at":"2099-01-01T00:00:00.000Z","status":"active"}"#
        let coupon = try decoder.decode(Coupon.self, from: Data(couponJSON.utf8))
        precondition(coupon.app.name == "Sketchpad" && coupon.batchID == "b_1" && coupon.remainingUSD == 0.8587)
        let offerJSON = #"{"batch_id":"b_1","app":{"id":"app-1","name":"Sketchpad"},"vendor":"openai","models":["gpt-4.1-mini"],"per_coupon_usd":1,"validity_days":7,"claim_deadline":"2099-01-01T00:00:00.000Z","claimable":false,"coupon":\#(couponJSON)}"#
        let offer = try decoder.decode(CouponPreview.self, from: Data(offerJSON.utf8))
        precondition(offer.canConnect && !offer.claimable && offer.coupon?.id == coupon.id && offer.validityDays == 7)
        for status in ["expired", "revoked", "exhausted"] {
            let closed = try decoder.decode(CouponPreview.self, from: Data(offerJSON.replacingOccurrences(of: #""status":"active""#, with: #""status":"\#(status)""#).utf8))
            precondition(!closed.canConnect)
            precondition(APIError.couponMessage(for: "coupon_" + status) != nil)
        }
        let sponsoredPairing = try decoder.decode(ConnectPreview.self, from: Data(#"{"app":{"name":"Sketchpad"},"vendor":"openai","requires_ask":true,"coupon":\#(offerJSON)}"#.utf8))
        precondition(sponsoredPairing.requiresAsk == true && sponsoredPairing.coupon?.coupon?.id == coupon.id)
        var automatic = try decoder.decode(ConnectPreview.self, from: Data(#"{"kind":"app","app":{"name":"Sketchpad"},"vendor":"openai","coupon_auto_applied":true,"key_billing_vendor":"openrouter","coupon":\#(offerJSON),"keys":[{"id":"a","name":"A","vendor":"openrouter","last4":"1111"},{"id":"b","name":"B","vendor":"openai","last4":"2222"},{"id":"c","name":"C","vendor":"openrouter","last4":"3333"}]}"#.utf8))
        precondition(automatic.keyProvider == .openRouter && automatic.alternativeKeys.map(\.id) == ["a", "c"])
        automatic.couponAutoApplied = false
        precondition(automatic.alternativeKeys.isEmpty)
        automatic.couponAutoApplied = nil
        precondition(automatic.alternativeKeys.isEmpty)
        let sponsoredGrant = try decoder.decode(GrantRecord.self, from: Data(#"{"id":"grant-1","app":{"id":"app-1","name":"Sketchpad"},"vendor":"openai","policy":{"mode":"ask"},"coupon":\#(couponJSON)}"#.utf8))
        precondition(sponsoredGrant.coupon?.id == coupon.id && !sponsoredGrant.trust && grant.coupon == nil)
        let fundedDetail = #"{"id":"req-1","grant_id":"grant-1","app":{"id":"app-1","name":"Sketchpad"},"vendor":"openai","model":"gpt-4.1-mini","status":"pending","estimated_usd":0.000028,"created_at":"2026-11-14T08:22:00Z","payload":{"system":"System prompt","messages":[{"role":"user","content":"User prompt"}]},"coupon":\#(couponJSON)}"#
        let sponsoredRequest = try decoder.decode(RequestRecord.self, from: Data(fundedDetail.utf8))
        precondition(sponsoredRequest.coupon?.id == coupon.id && !sponsoredRequest.canApproveWithSwipe)
        precondition(sponsoredRequest.readableMessages.map(\.text) == ["System prompt", "User prompt"])
        let mergedFunding = RequestHistory.merging(existing: [sponsoredRequest], incoming: [request])
        precondition(mergedFunding.first?.coupon?.id == coupon.id && mergedFunding.first?.canApproveWithSwipe == false)

        let detailPayload = JSONValue.object(["prompt": .string("immutable payload")])
        let detailResponse = JSONValue.object(["answer": .string("saved response")])
        let existingPage = [
            makeRequest(id: "req_latest", status: "sending", createdAt: "2026-11-14T08:23:00Z"),
            makeRequest(id: "req_detail", status: "pending", createdAt: "2026-11-14T08:22:00.500Z", payload: detailPayload, response: detailResponse),
            makeRequest(id: "req_older", status: "completed", createdAt: "2026-11-14T08:21:00Z")
        ]
        let refreshedPage = [
            makeRequest(id: "req_latest", status: "completed", createdAt: "2026-11-14T08:23:00Z"),
            makeRequest(id: "req_detail", status: "uncertain", createdAt: "2026-11-14T08:22:00.500Z"),
            makeRequest(id: "req_tie_a", status: "denied", createdAt: "2026-11-14T08:22:00.500Z"),
            makeRequest(id: "req_tie_a", status: "expired", createdAt: "2026-11-14T08:22:00.500Z")
        ]
        let merged = RequestHistory.merging(existing: existingPage, incoming: refreshedPage)
        precondition(merged.map(\.id) == ["req_latest", "req_tie_a", "req_detail", "req_older"])
        precondition(merged[0].status == "completed" && merged[1].status == "expired")
        precondition(merged[2].status == "uncertain" && merged[2].payload == detailPayload && merged[2].response == detailResponse)

        var cursor = RequestHistoryCursor()
        let oldest = makeRequest(id: "req_old", status: "completed", createdAt: "2026-11-14T08:00:00.000Z")
        let fresh = [makeRequest(id: "req_new_a", status: "completed", createdAt: "2026-11-14T10:00:00.000Z"), makeRequest(id: "req_new_b", status: "completed", createdAt: "2026-11-14T09:00:00.000Z")]
        cursor.refresh(page: [oldest], existingIDs: [], pageSize: 2)
        precondition(!cursor.hasMore)
        cursor.refresh(page: fresh, existingIDs: [oldest.id], pageSize: 2)
        precondition(cursor.hasMore && cursor.beforeID == "req_new_b", "A new head must page into the gap, not skip to retained old records.")
        cursor.advance(page: [oldest], from: "req_new_b", pageSize: 2)
        precondition(!cursor.hasMore && cursor.beforeID == oldest.id)
        cursor.refresh(page: fresh, existingIDs: Set(fresh.map(\.id) + [oldest.id]), pageSize: 2)
        precondition(!cursor.hasMore, "An overlapping refresh must preserve the completed history state.")

        let client = APIClient(baseURL: "https://keyala.example", allowLocalHTTP: false, token: "session")
        let pagePath = APIClient.requestListPath(limit: 100, beforeID: "req_oldest")
        let pageURL = try client.resolvedURL(for: pagePath)
        let pageQuery = Dictionary(uniqueKeysWithValues: (URLComponents(url: pageURL, resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, $0.value ?? "") })
        precondition(pageURL.path == "/v1/me/requests" && pageQuery["limit"] == "100" && pageQuery["before_id"] == "req_oldest")

        let url = try client.resolvedURL(for: "/v1/me/requests?limit=100")
        precondition(url.path == "/v1/me/requests" && URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.first?.value == "100")
        do {
            _ = try APIClient(baseURL: "http://remote.example", allowLocalHTTP: true, token: nil).resolvedURL(for: "/v1/me/keys")
            preconditionFailure("Remote HTTP must be rejected even when local HTTP is enabled.")
        } catch APIError.insecureServer { }
        let localURL = try APIClient(baseURL: "http://127.0.0.1:8080", allowLocalHTTP: true, token: nil).resolvedURL(for: "/v1/me/keys")
        precondition(localURL.path == "/v1/me/keys")
        let period = UsagePeriod.days(7, now: ISO8601DateFormatter().date(from: "2026-12-06T23:59:59Z")!)
        precondition(period.from == "2026-11-30" && period.to == "2026-12-07", "UTC boundaries must not depend on device timezone")
        let unknownStats = try decoder.decode(UsageStats.self, from: Data(#"{"requests":1,"completed":1,"failed":0,"denied":0,"expired":0,"uncertain":0,"pending":0,"unmetered":1,"cost_micro":null,"cost_usd":null,"input_tokens":null,"output_tokens":null}"#.utf8))
        precondition(unknownStats.costMicro == nil && unknownStats.unmetered == 1 && unknownStats.inputTokens == nil && unknownStats.outputTokens == nil)
        let knownFreeStats = try decoder.decode(UsageStats.self, from: Data(#"{"requests":1,"completed":1,"failed":0,"denied":0,"expired":0,"uncertain":0,"pending":0,"unmetered":0,"cost_micro":0,"cost_usd":0,"input_tokens":8,"output_tokens":2}"#.utf8))
        precondition(knownFreeStats.costMicro == 0 && knownFreeStats.inputTokens == 8)
        let draft = StatementDraft(period: period, scope: StatementScope(type: "key", id: "key_work", label: "Private label"), appIDs: ["app_work"])
        let draftJSON = try JSONSerialization.jsonObject(with: JSONEncoder().encode(draft)) as! [String: Any]
        precondition(Set((draftJSON["period"] as! [String: Any]).keys) == ["from", "to"])
        precondition((draftJSON["scope"] as! [String: Any])["label"] == nil, "Do not send frozen response metadata back in create requests")
        precondition((draftJSON["formats"] as! [String]).contains("pdf"))
        let registry = try decoder.decode([ProviderDefinition].self, from: Data(#"[{"id":"future","name":"Future","logo_url":null,"key_pattern_hint":"secret","capabilities":["key_check","future_capability"],"console_url":"https://example.invalid/keys"}]"#.utf8))
        precondition(registry[0].provider.rawValue == "future" && registry[0].capabilities.contains("future_capability"))
        let vendors = try decoder.decode([ProviderDefinition].self, from: Data("""
        [{"id":"elevenlabs","name":"ElevenLabs","key_pattern_hint":"","capabilities":["key_check"],"console_url":""},
         {"id":"gemini","name":"Gemini","key_pattern_hint":"Gemini API key","capabilities":["proxy","key_check"],"console_url":""},
         {"id":"xai","name":"xAI Grok","key_pattern_hint":"","capabilities":["proxy","key_check"],"console_url":""},
         {"id":"other","name":"Other","key_pattern_hint":"","capabilities":["proxy"],"console_url":""}]
        """.utf8))
        precondition(ProviderDefinition.keyProviders(vendors).map(\.id) == ["elevenlabs", "gemini", "xai"])
        precondition(ProviderDefinition.keyProviders(vendors, excluding: [.gemini]).map(\.id) == ["elevenlabs", "xai"])
        precondition(ProviderDefinition.keyProviders([vendors[3]]).isEmpty)
        precondition(ProviderDefinition.keyProviders([]) == Provider.allCases)
        precondition(vendors[1].keyHint == "AQ.Ab… or AIza…")
        precondition(vendors[2].displayName == "Grok (xAI)")
        let plusURL = try client.resolvedURL(for: "/v1/me/statements/options?scope_id=R%2BD%20%E6%97%A5%E6%9C%AC&scope_type=project")
        precondition(plusURL.absoluteString.contains("R%2BD"), "Preserve escaped plus for Axum form query decoding")
        let rawPlusURL = try client.resolvedURL(for: "/v1/me/statements/options?scope_id=R+D")
        precondition(rawPlusURL.absoluteString.contains("R%2BD"))
        let pairingKeys = try decoder.decode(ConnectPreview.self, from: Data(#"{"app":{"name":"Work"},"vendor":"openai","keys":[{"id":"key_work","name":"Work","vendor":"openai","last4":"work"}]}"#.utf8))
        precondition(pairingKeys.keys?.first?.id == "key_work")
        let connections = try JSONDecoder().decode([UsageConnection].self, from: Data("""
        [{"id":"uc_open","key_id":"key_open","vendor":"openrouter","key_name":"Work","key_last4":"1234",
          "scope":"key","created_at":"2026-12-07T00:00:00Z","latest":{"synced_at":"2026-12-07T01:00:00.125Z",
          "period_start":null,"period_end":null,"unit":"usd","used":0,"limit":null,"remaining":null,"reset_at":null,"source":"openrouter:key"}},
         {"id":"uc_voice","key_id":"key_voice","vendor":"elevenlabs","key_name":"Voice","key_last4":"2345",
          "scope":"account","created_at":"2026-12-07T00:00:00Z","latest":{"synced_at":"2026-12-07T01:00:00Z",
          "period_start":null,"period_end":"2027-01-01T00:00:00Z","unit":"characters","used":1200,"limit":5000,
          "remaining":3800,"reset_at":"2027-01-01T00:00:00Z","source":"elevenlabs:subscription"}}]
        """.utf8))
        precondition(connections[0].scope == .key && connections[0].latest?.unit == .usd)
        precondition(connections[0].latest?.used == 0 && connections[0].latest?.limit == nil)
        precondition(connections[1].scope == .account && connections[1].latest?.unit == .characters)
        precondition(connections[1].latest?.remaining == 3800 && connections[1].latest?.resetAt == connections[1].latest?.periodEnd)
        let oneDay = ISO8601DateFormatter().date(from: "2026-12-08T01:00:00Z")!
        precondition(connections[1].latest?.isStale(at: oneDay) == false)
        precondition(connections[1].latest?.isStale(at: oneDay.addingTimeInterval(1)) == true)
        precondition(connections[0].latest?.isStale(at: oneDay) == false)
        print("Keyala contract checks passed")
    }

    static func makeRequest(id: String, status: String, createdAt: String, payload: JSONValue? = nil, response: JSONValue? = nil) -> RequestRecord {
        RequestRecord(id: id, appID: "app-1", appName: "Sketchpad", provider: .openAI, model: "gpt-4.1-mini", status: status, createdAt: createdAt, expiresAt: nil, payload: payload, estimatedCostMicrousd: 28, actualCostMicrousd: nil, response: response, error: nil)
    }
}
