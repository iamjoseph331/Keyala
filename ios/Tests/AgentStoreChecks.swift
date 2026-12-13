import Foundation

@main enum AgentStoreChecks {
    @MainActor static func main() async throws {
        precondition(DemoFixtures.requests.allSatisfy { $0.grantKind == "app" })
        precondition(DemoFixtures.requests.first { $0.coupon == nil && $0.status == "pending" }!.canApproveWithSwipe)
        precondition(!DemoFixtures.requests.first { $0.coupon != nil }!.canApproveWithSwipe)
        let suite = "keyala-agent-check-" + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = AppStore(defaults: defaults)
        // Never start the store or load a saved session. Every allowed call fails locally for missingSession.
        let data = Data(#"{"id":"fixture-request","grant_kind":"agent","client_label":"Fixture computer","app":{"id":"fixture","name":"Local agent"},"vendor":"openai","model":"fixture","status":"pending","created_at":"2026-12-10T00:00:00Z","estimated_usd":0.01,"payload":{"messages":[]}}"#.utf8)
        var request = try JSONDecoder().decode(RequestRecord.self, from: data)
        request.grantID = "fixture-grant"
        store.requests = [request]
        await store.decide(request, approve: true)
        precondition(store.errorMessage.contains("review it before approving"))
        store.errorMessage = ""
        await store.decide(request, approve: true, policy: Policy(mode: "trust"), reviewed: true)
        precondition(store.errorMessage.isEmpty && store.requests[0].status == "pending")
        // A dialog may still hold an older app-shaped snapshot. Authority comes from
        // the latest request in the store, even before grants have been loaded.
        var staleApp = request
        staleApp.grantKind = "app"
        for kind: String? in ["agent", "unknown", "", nil] {
            var latest = request
            latest.grantKind = kind
            store.requests = [latest]
            await store.decide(staleApp, approve: true, policy: Policy(mode: "trust"), reviewed: true)
            precondition(store.errorMessage.isEmpty && store.requests[0].status == "pending")
            await store.decide(staleApp, approve: true, reviewed: false)
            precondition(store.errorMessage.contains("review it before approving"))
            store.errorMessage = ""
        }
        for status in ["expired", "denied", "completed", "failed", "uncertain", "sending"] {
            var latest = request
            latest.status = status
            store.requests = [latest]
            await store.decide(request, approve: true, reviewed: true)
            precondition(store.errorMessage.isEmpty && store.requests[0].status == status)
        }
        store.requests = []
        await store.decide(request, approve: true, reviewed: true)
        precondition(store.errorMessage.isEmpty && store.requests.isEmpty)
        let grant = try JSONDecoder().decode(GrantRecord.self, from: Data(#"{"id":"fixture-grant","kind":"agent","app":{"id":"fixture","name":"Local agent"},"vendor":"openai","policy":{"mode":"ask","expires_at":"2099-01-01T00:00:00Z"}}"#.utf8))
        store.grants = [grant]
        precondition(store.canReviewAgentRequest(request))
        var expiredGrant = grant
        expiredGrant.expiresAt = "2020-01-01T00:00:00Z"
        store.grants = [expiredGrant]
        precondition(!store.canReviewAgentRequest(request))
        let expiredUpdate = await store.update(expiredGrant, policy: Policy(mode: "count", remainingCount: 2))
        precondition(!expiredUpdate)
        store.grants = []
        precondition(!store.canReviewAgentRequest(request))
        store.grants = [grant]
        let updated = await store.update(grant, policy: Policy(mode: "trust"))
        precondition(!updated && store.errorMessage.isEmpty)
        do {
            try await store.rebindGrant(grant, keyID: "fixture-other-key")
            fatalError("Agent rebind reached the API")
        } catch APIError.http(let status, _) { precondition(status == 409) }
        print("KFA store checks passed: Agent review, stale trust and rebind actions blocked without a session or network")
    }
}
