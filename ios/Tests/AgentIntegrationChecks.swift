import Foundation

/// Run only against a fresh loopback backend launched with KEYALA_VENDOR_MOCK=1 and KEYALA_AGENTS=1.
@main enum AgentIntegrationChecks {
    static func main() async throws {
        guard CommandLine.arguments.count == 2,
              let url = URL(string: CommandLine.arguments[1]), url.scheme == "http", url.host == "127.0.0.1" else {
            fatalError("Pass the isolated loopback mock server URL")
        }
        let base = CommandLine.arguments[1]
        let api = APIClient(baseURL: base, allowLocalHTTP: true, token: nil)
        let email = "kfa-" + UUID().uuidString + "@example.com"
        let session = try await api.devLogin(email: email)
        api.token = session.sessionToken
        do {
            try await check(api, base: base)
        } catch {
            _ = try? await api.deleteAccount(AccountDeletionRequest(email: email))
            throw error
        }
        _ = try await api.deleteAccount(AccountDeletionRequest(email: email))
        print("KFA native integration passed: 8-char pairing, request identity without grants, mandatory review, count/budget, fixed end, trust/rebind refusal, completion and cleanup")
    }

    private static func check(_ api: APIClient, base: String) async throws {
        let key = try await api.addKey(provider: .gemini, value: "AIza-local-kfa-fixture-not-real", label: "Fixture A")
        let other = try await api.addKey(provider: .gemini, value: "AIza-local-kfa-second-not-real", label: "Fixture B")
        let pair = try await wire(base, "/v1/agent/connect", body: ["vendor": "gemini", "client_label": "Fixture computer"])
        let code = pair["connect_code"] as! String
        precondition(code.count == 11 && PairingLink.code(from: code) == code)
        precondition(PairingLink.code(from: "keyala://connect/" + code) == code)
        let preview = try await api.connectPreview(code: code)
        precondition(preview.isAgent && preview.clientLabel == "Fixture computer" && preview.keyProvider == .gemini)
        for policy in [Policy(mode: "count", remainingCount: 2), Policy(mode: "budget", remainingUSD: 1), Policy(mode: "trust", alertUSDPerDay: 1)] {
            do {
                try await api.connectDecision(code: code, approve: true, policy: policy, billingVendor: .gemini, keyID: key.id)
                fatalError("Agent pairing accepted a policy other than Ask")
            } catch APIError.http(let status, let message) {
                precondition(status == 400 && !message.isEmpty)
            }
        }
        try await api.connectDecision(code: code, approve: true, policy: .once, billingVendor: .gemini, keyID: key.id)
        let paired = try await wire(base, "/v1/connect/" + code, token: pair["connect_secret"] as? String)
        let grantToken = paired["grant_token"] as! String
        let binding = try await wire(base, "/v1/agent/grant", token: grantToken)
        let grantID = binding["grant_id"] as! String
        let end = binding["expires_at"] as! String
        let pending = try await wire(base, "/v1/gemini/chat/completions", token: grantToken,
            body: ["model": "gemini-3.6-flash", "max_tokens": 16,
                   "messages": [["role": "user", "content": "Fictional KFA integration fixture"]]])
        let id = pending["request_id"] as! String
        // No grants fetch precedes either request check.
        let detail = try await api.request(id: id)
        precondition(detail.isAgent && detail.clientLabel == "Fixture computer" && detail.grantID == grantID)
        precondition(detail.requiresFullReview && !detail.allowsTrust && !detail.canApproveWithSwipe)
        let list = try await api.requests(status: "pending")
        precondition(list.first { $0.id == id }?.isAgent == true)
        let grant = try await api.grants().first { $0.id == grantID }!
        precondition(grant.isAgent && grant.expiresAt == end)
        do {
            _ = try await api.updatePolicy(id: grantID, policy: Policy(mode: "trust", alertUSDPerDay: 1))
            fatalError("Agent trust was accepted")
        } catch APIError.http(let status, _) { precondition(status == 400) }
        do {
            _ = try await api.rebindGrant(id: grantID, keyID: other.id)
            fatalError("Agent rebind was accepted")
        } catch APIError.http(let status, _) { precondition(status == 409) }
        _ = try await api.decide(id: id, approve: true, policy: Policy(mode: "count", remainingCount: 2))
        var result = try await api.request(id: id)
        for _ in 0..<80 where ["pending", "approved", "sending"].contains(result.status) {
            try await Task.sleep(for: .milliseconds(100))
            result = try await api.request(id: id)
        }
        precondition(result.status == "completed" && result.isAgent && result.keyID == key.id)
        let after = try await api.grants().first { $0.id == grantID }!
        precondition(after.maxRequests == 1 && after.expiresAt == end && after.keyID == key.id)
        let budget = try await api.updatePolicy(id: grantID, policy: Policy(mode: "budget", remainingUSD: 1))
        precondition(budget.budgetMicrousd == 1_000_000 && budget.expiresAt == end)
        _ = try await api.updatePolicy(id: grantID, policy: .once)
        let waiting = try await wire(base, "/v1/gemini/chat/completions", token: grantToken,
            body: ["model": "gemini-3.6-flash", "max_tokens": 16,
                   "messages": [["role": "user", "content": "Fictional revoked request"]]])
        let waitingID = waiting["request_id"] as! String
        try await api.revoke(id: grantID)
        let revoked = try await api.request(id: waitingID)
        precondition(revoked.status == "denied" && revoked.response == nil)
        do {
            _ = try await api.decide(id: waitingID, approve: true, policy: .once)
            fatalError("A stale approval succeeded after revocation")
        } catch APIError.http(let status, _) { precondition(status == 409) }
    }

    private static func wire(_ base: String, _ path: String, token: String? = nil, body: [String: Any]? = nil) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: base + path)!)
        request.httpMethod = body == nil ? "GET" : "POST"
        if let token { request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization") }
        if let body {
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        request.setValue("0", forHTTPHeaderField: "X-Keyala-Wait")
        request.setValue(UUID().uuidString, forHTTPHeaderField: "Idempotency-Key")
        let (data, response) = try await URLSession.shared.data(for: request)
        let status = (response as! HTTPURLResponse).statusCode
        guard (200..<300).contains(status) else { throw APIError.http(status, "KFA fixture request failed at " + path) }
        return try JSONSerialization.jsonObject(with: data) as! [String: Any]
    }
}
