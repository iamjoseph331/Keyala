import Foundation

struct Provider: RawRepresentable, Codable, CaseIterable, Identifiable, Hashable {
    var rawValue: String
    init(rawValue: String) { self.rawValue = rawValue == "grok" ? "xai" : rawValue }
    static let openAI = Provider(rawValue: "openai")
    static let anthropic = Provider(rawValue: "anthropic")
    static let openRouter = Provider(rawValue: "openrouter")
    static let gemini = Provider(rawValue: "gemini")
    static let allCases: [Provider] = [.openAI, .anthropic, .openRouter]
    var id: String { rawValue }
    var title: String { ["openai": "OpenAI", "anthropic": "Anthropic", "openrouter": "OpenRouter", "elevenlabs": "ElevenLabs", "gemini": "Gemini (Google)", "xai": "Grok (xAI)"][rawValue] ?? rawValue }
    var keyPlaceholder: String { ["openai": "sk-...", "anthropic": "sk-ant-...", "openrouter": "sk-or-v1-...", "gemini": "AQ.Ab… or AIza…"][rawValue] ?? "API key" }
    var keysURL: URL { URL(string: ["openai": "https://platform.openai.com/api-keys", "anthropic": "https://platform.claude.com/settings/keys", "openrouter": "https://openrouter.ai/settings/keys"][rawValue] ?? "https://keyala.io/docs/")! }
    init(from decoder: Decoder) throws { self.init(rawValue: try decoder.singleValueContainer().decode(String.self)) }
    func encode(to encoder: Encoder) throws { var c = encoder.singleValueContainer(); try c.encode(rawValue) }
}

struct RoutingPreferences: Codable {
    var openRouterForDirectAPIs = false
    enum CodingKeys: String, CodingKey { case openRouterForDirectAPIs = "openrouter_for_direct_apis" }
}

struct ProviderDefinition: Codable, Identifiable {
    var id: String
    var name: String
    var logoURL: String?
    var keyPatternHint: String
    var capabilities: [String]
    var consoleURL: String
    var provider: Provider { Provider(rawValue: id) }
    var keyHint: String { provider == .gemini ? provider.keyPlaceholder : keyPatternHint }
    var displayName: String { id == "xai" ? provider.title : name }

    static func keyProviders(_ registry: [Self], excluding visible: [Provider] = []) -> [Provider] {
        let candidates = registry.isEmpty ? Provider.allCases
            : registry.filter { $0.capabilities.contains("key_check") }.map(\.provider)
        var seen = Set(visible)
        return candidates.filter { seen.insert($0).inserted }
    }

    enum CodingKeys: String, CodingKey { case id, name, capabilities; case logoURL = "logo_url", keyPatternHint = "key_pattern_hint", consoleURL = "console_url" }
}

struct Coupon: Codable, Identifiable {
    struct App: Codable {
        let id: String
        let name: String
        let homepage: String?
        let iconURL: String?

        enum CodingKeys: String, CodingKey { case id, name, homepage; case iconURL = "icon_url" }
    }

    enum Status: String, Codable {
        case active, expired, revoked, exhausted

        var title: String { rawValue.capitalized }
    }

    let id: String
    let batchID: String
    let app: App
    let vendor: Provider
    let models: [String]
    let remainingUSD: Double
    let expiresAt: String
    let status: Status

    enum CodingKeys: String, CodingKey {
        case id, app, vendor, models, status
        case batchID = "batch_id", remainingUSD = "remaining_usd", expiresAt = "expires_at"
    }
}

struct CouponPreview: Decodable {
    let batchID: String
    let app: Coupon.App
    let vendor: Provider
    let models: [String]
    let perCouponUSD: Double
    let validityDays: Int
    let claimDeadline: String
    let claimable: Bool
    let coupon: Coupon?

    var canConnect: Bool { coupon.map { $0.status == .active } ?? claimable }

    enum CodingKeys: String, CodingKey {
        case app, vendor, models, claimable, coupon
        case batchID = "batch_id", perCouponUSD = "per_coupon_usd", validityDays = "validity_days", claimDeadline = "claim_deadline"
    }
}

struct RequestRecord: Codable, Identifiable {
    var decidedSource: String?
    var uncertainReason: String?
    struct Review: Codable { let verdict: String }
    var review: Review?

    var recordNotes: [String] {
        var notes: [String] = []
        switch decidedSource {
        case "app": notes.append(localized("Decision made on the phone"))
        case "policy": notes.append(localized("Allowed by your rule"))
        case "expiry": notes.append(localized("Decision time expired"))
        case "grant_revoked": notes.append(localized("Connection revoked"))
        case "stop_all": notes.append(localized("All connections stopped"))
        case "app_deleted": notes.append(localized("App deleted"))
        case "claim_refused": notes.append(localized("Permission check failed before sending"))
        case "coupon_revoked": notes.append(localized("Coupon revoked"))
        case "coupon_closed": notes.append(localized("Coupon closed"))
        default: break
        }
        guard status == "uncertain" else { return notes }
        switch uncertainReason {
        case "startup_recovery": notes.append(localized("Server restarted during processing"))
        case "timeout": notes.append(localized("Provider timed out"))
        case "network": notes.append(localized("Network connection interrupted"))
        case "response_cut": notes.append(localized("Provider response interrupted"))
        case "stuck": notes.append(localized("Sending did not finish in time"))
        default: break
        }
        switch review?.verdict {
        case "executed": notes.append(localized("Operator review suggests the call ran. The outcome remains uncertain."))
        case "not_executed": notes.append(localized("Operator review suggests the call did not run. The outcome remains uncertain."))
        case "still_unknown": notes.append(localized("Operator review could not determine whether the call ran."))
        default: break
        }
        return notes
    }

    var id: String
    var appID: String
    var grantID: String? = nil
    var grantKind: String? = nil
    var clientLabel: String? = nil
    var keyLabel: GrantKeyLabel? = nil
    var isAgent: Bool { grantKind == "agent" }
    var allowsTrust: Bool { grantKind == "app" }
    var requiresFullReview: Bool { coupon != nil || grantKind != "app" }
    var appName: String
    var provider: Provider
    var billingVendor: Provider? = nil
    var keyID: String? = nil
    var keyVersion: Int? = nil
    var inputTokens: Int64? = nil
    var outputTokens: Int64? = nil
    var upstreamModel: String? = nil
    var coupon: Coupon? = nil
    var model: String
    var status: String
    var createdAt: String
    var expiresAt: String?
    var payload: JSONValue?
    var actualCostMicrousd: Int64?
    var response: JSONValue?
    var error: String?
    var isDemo: Bool = false
    var estimatedCostMicrousd: Int64
    var actualUSD: String { actualCostMicrousd.map { String(format: "$%.6f", Double($0) / 1_000_000) } ?? "Not reported" }
    var estimatedUSD: String { String(format: "$%.6f", Double(estimatedCostMicrousd) / 1_000_000) }

    enum CodingKeys: String, CodingKey { case decidedSource = "decided_source", uncertainReason = "uncertain_reason", review; case id, status, model, payload, response, error, coupon, key; case grantKind = "grant_kind", clientLabel = "client_label"; case keyID = "key_id", keyVersion = "key_version", inputTokens = "input_tokens", outputTokens = "output_tokens"; case billingVendor = "billing_vendor", upstreamModel = "upstream_model", grantID = "grant_id", app, vendor, provider, createdAt = "created_at", expiresAt = "expires_at", actualUSD = "actual_usd", estimatedUSD = "estimated_usd" }
    init(id: String, appID: String, grantKind: String? = nil, appName: String, provider: Provider, model: String, status: String, createdAt: String, expiresAt: String?, payload: JSONValue?, payloadSHA256: String? = nil, estimatedCostMicrousd: Int64, reservedCostMicrousd: Int64 = 0, actualCostMicrousd: Int64?, response: JSONValue?, error: String?, isDemo: Bool = false, coupon: Coupon? = nil) {
        self.id = id; self.appID = appID; self.grantKind = grantKind; self.appName = appName; self.provider = provider; self.model = model; self.status = status; self.createdAt = createdAt; self.expiresAt = expiresAt; self.payload = payload; self.estimatedCostMicrousd = estimatedCostMicrousd; self.actualCostMicrousd = actualCostMicrousd; self.response = response; self.error = error; self.isDemo = isDemo; self.coupon = coupon
    }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        decidedSource = try c.decodeIfPresent(String.self, forKey: .decidedSource)
        uncertainReason = try c.decodeIfPresent(String.self, forKey: .uncertainReason)
        review = try c.decodeIfPresent(Review.self, forKey: .review)
        grantID = try c.decodeIfPresent(String.self, forKey: .grantID)
        grantKind = try c.decodeIfPresent(String.self, forKey: .grantKind)
        clientLabel = try c.decodeIfPresent(String.self, forKey: .clientLabel)
        keyLabel = try c.decodeIfPresent(GrantKeyLabel.self, forKey: .key)
        let app = try c.decodeIfPresent(WireApp.self, forKey: .app)
        id = try c.decode(String.self, forKey: .id); appID = try app?.id ?? c.decodeIfPresent(String.self, forKey: .grantID) ?? ""
        appName = app?.name ?? "App"; provider = try c.decodeIfPresent(Provider.self, forKey: .vendor) ?? c.decode(Provider.self, forKey: .provider)
        billingVendor = try c.decodeIfPresent(Provider.self, forKey: .billingVendor); upstreamModel = try c.decodeIfPresent(String.self, forKey: .upstreamModel)
        coupon = try c.decodeIfPresent(Coupon.self, forKey: .coupon)
        keyID = try c.decodeIfPresent(String.self, forKey: .keyID); keyVersion = try c.decodeIfPresent(Int.self, forKey: .keyVersion); inputTokens = try c.decodeIfPresent(Int64.self, forKey: .inputTokens); outputTokens = try c.decodeIfPresent(Int64.self, forKey: .outputTokens)
        model = try c.decode(String.self, forKey: .model); status = try c.decode(String.self, forKey: .status); createdAt = try c.decode(String.self, forKey: .createdAt)
        expiresAt = try c.decodeIfPresent(String.self, forKey: .expiresAt); payload = try c.decodeIfPresent(JSONValue.self, forKey: .payload)
        estimatedCostMicrousd = try microUSD(c.decodeIfPresent(Double.self, forKey: .estimatedUSD), decoder: decoder) ?? 0
        actualCostMicrousd = try microUSD(c.decodeIfPresent(Double.self, forKey: .actualUSD), decoder: decoder)
        response = try c.decodeIfPresent(JSONValue.self, forKey: .response); error = try c.decodeIfPresent(String.self, forKey: .error); isDemo = false
    }
    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self); try c.encode(id, forKey: .id); try c.encode(grantID ?? appID, forKey: .grantID); try c.encode(provider, forKey: .vendor)
        try c.encodeIfPresent(decidedSource, forKey: .decidedSource)
        try c.encodeIfPresent(uncertainReason, forKey: .uncertainReason)
        try c.encodeIfPresent(review, forKey: .review)
        try c.encode(model, forKey: .model); try c.encode(status, forKey: .status); try c.encode(createdAt, forKey: .createdAt); try c.encodeIfPresent(expiresAt, forKey: .expiresAt)
        try c.encodeIfPresent(payload, forKey: .payload); try c.encodeIfPresent(response, forKey: .response); try c.encodeIfPresent(error, forKey: .error)
        try c.encodeIfPresent(grantKind, forKey: .grantKind); try c.encodeIfPresent(clientLabel, forKey: .clientLabel)
        try c.encodeIfPresent(keyLabel, forKey: .key)
        try c.encodeIfPresent(coupon, forKey: .coupon)
        try c.encode(Double(estimatedCostMicrousd) / 1_000_000, forKey: .estimatedUSD); try c.encodeIfPresent(actualCostMicrousd.map { Double($0) / 1_000_000 }, forKey: .actualUSD)
    }
}

enum RequestHistory {
    // Before the app had a switch, OS authorization was the opt-in.
    static func restoreNotifications(saved: Bool?, authorized: Bool) -> Bool {
        authorized && (saved ?? true)
    }

    static func needsOlderPending(head: [RequestRecord], pageSize: Int, previousNewest: String?,
                                  knownOlder: Bool, pollIsRecent: Bool) -> Bool {
        guard head.count == pageSize else { return false }
        // New requests enter at the head. Only a gap can hide new pending IDs.
        guard let previousNewest, head.contains(where: { $0.id == previousNewest }) else { return true }
        return knownOlder && !pollIsRecent
    }

    static func unreadLabel(_ count: Int) -> String? {
        count == 0 ? nil : count > 99 ? "99+" : String(count)
    }

    static func shouldReturn(approvedHere: Bool, status: String, active: Bool, voiceOver: Bool) -> Bool {
        approvedHere && active && !voiceOver && ["completed", "failed"].contains(status)
    }

    static func merging(existing: [RequestRecord], incoming: [RequestRecord]) -> [RequestRecord] {
        var byID = existing.reduce(into: [String: RequestRecord]()) { $0[$1.id] = $1 }
        for received in incoming {
            var current = received
            if let old = byID[received.id] {
                // A list fetch started before a decision may arrive after it.
                if current.status == "pending" && old.status != "pending" { continue }
                if ["completed", "failed", "denied", "expired"].contains(old.status),
                   ["approved", "sending"].contains(current.status) { continue }
                if current.payload == nil { current.payload = old.payload }
                if current.response == nil { current.response = old.response }
                if current.coupon == nil { current.coupon = old.coupon }
            }
            byID[received.id] = current
        }
        // The server emits fixed-width UTC millisecond timestamps, matching its cursor order.
        return byID.values.sorted { $0.createdAt == $1.createdAt ? $0.id > $1.id : $0.createdAt > $1.createdAt }
    }
}

struct RequestHistoryCursor {
    private(set) var beforeID: String?
    private(set) var hasMore = false

    mutating func refresh(page: [RequestRecord], existingIDs: Set<String>, pageSize: Int) {
        if page.count < pageSize {
            beforeID = page.last?.id
            hasMore = false
        } else if beforeID == nil || !page.contains(where: { existingIDs.contains($0.id) }) {
            // A full new head can leave a gap ahead of retained older records.
            beforeID = page.last?.id
            hasMore = true
        }
    }

    mutating func advance(page: [RequestRecord], from cursor: String, pageSize: Int) {
        beforeID = page.last?.id ?? cursor
        hasMore = page.count == pageSize && beforeID != cursor
    }
}

struct KeyCheck: Codable {
    var result: String
    var endpoint: String?
    var checkedAt: String?
    enum CodingKeys: String, CodingKey { case result, endpoint; case checkedAt = "checked_at" }
}

struct KeyRecord: Codable, Identifiable {
    var id: String
    var provider: Provider
    var label: String
    var lastFour: String
    var createdAt: String?
    var purpose: String? = nil
    var project: String? = nil
    var status: String = "active"
    var keyVersion: Int = 1
    var check: KeyCheck? = nil
    var lastUsedViaKeyalaAt: String? = nil
    var grantCount: Int = 0
    var checked: Bool? { check.map { $0.result == "valid" } }
    enum CodingKeys: String, CodingKey { case id, purpose, project, status, check; case provider = "vendor", label = "name", lastFour = "last4", createdAt = "created_at", keyVersion = "key_version", lastUsedViaKeyalaAt = "last_used_via_keyala_at", grantCount = "grant_count" }
    init(id: String, provider: Provider, label: String, lastFour: String, createdAt: String? = nil) { self.id = id; self.provider = provider; self.label = label; self.lastFour = lastFour; self.createdAt = createdAt }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id); provider = try c.decode(Provider.self, forKey: .provider)
        label = try c.decode(String.self, forKey: .label); lastFour = try c.decode(String.self, forKey: .lastFour)
        createdAt = try c.decodeIfPresent(String.self, forKey: .createdAt); purpose = try c.decodeIfPresent(String.self, forKey: .purpose); project = try c.decodeIfPresent(String.self, forKey: .project)
        status = try c.decodeIfPresent(String.self, forKey: .status) ?? "active"; keyVersion = try c.decodeIfPresent(Int.self, forKey: .keyVersion) ?? 1
        check = try c.decodeIfPresent(KeyCheck.self, forKey: .check); lastUsedViaKeyalaAt = try c.decodeIfPresent(String.self, forKey: .lastUsedViaKeyalaAt); grantCount = try c.decodeIfPresent(Int.self, forKey: .grantCount) ?? 0
    }
}

struct GrantRecord: Codable, Identifiable {
    struct BlockedCalls: Codable {
        let since: String
        let total: Int
        let byReason: [String: Int]
        enum CodingKeys: String, CodingKey { case since, total, byReason = "by_reason" }

        private struct Count: Decodable {
            let value: Int?
            init(from decoder: Decoder) throws {
                value = try? decoder.singleValueContainer().decode(Int.self)
            }
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            since = try c.decode(String.self, forKey: .since)
            total = try c.decode(Int.self, forKey: .total)
            let counts = try c.decode([String: Count].self, forKey: .byReason)
            byReason = counts.compactMapValues(\.value).filter { $0.value >= 0 }
        }

        static func label(for reason: String) -> String {
            switch reason {
            case "cost_over_limit": localized("Cost exceeds the limit")
            case "cost_not_estimable": localized("Cost could not be estimated")
            case "model_not_allowed": localized("Model not allowed")
            case "model_not_priced": localized("Model pricing unavailable")
            case "model_not_routable": localized("Model unavailable via OpenRouter")
            case "vendor_mismatch": localized("Provider mismatch")
            case "invalid_request": localized("Invalid request format")
            case "unsupported_option": localized("Unsupported option")
            case "unsupported_content": localized("Unsupported content")
            case "streaming_unsupported": localized("Streaming unavailable")
            case "input_too_large": localized("Input exceeds the limit")
            case "max_tokens_too_large": localized("Token limit too high")
            case "idempotency_conflict": localized("Request ID reused with different content")
            case "idempotency_key_required": localized("Missing idempotency key")
            case "too_many_pending": localized("Too many pending requests")
            case "rate_limited": localized("Too many calls")
            case "audio_storage_full": localized("Audio storage full")
            case "agents_disabled": localized("Agent access disabled")
            case "no_key": localized("No key available")
            case "insufficient_allowance": localized("Insufficient allowance")
            case "coupon_exhausted": localized("Coupon used up")
            case "coupon_expired": localized("Coupon expired")
            case "coupon_model_not_allowed": localized("Model excluded by coupon")
            case "coupon_revoked": localized("Coupon revoked")
            case "coupon_closed": localized("Coupon closed")
            default: reason
            }
        }
    }
    var blockedCalls: BlockedCalls?

    var kind: String? = nil
    var clientLabel: String? = nil
    var keyLabel: GrantKeyLabel? = nil
    var isAgent: Bool { kind == "agent" }
    var keyID: String? = nil
    var id: String
    var appID: String
    var appName: String
    var provider: Provider
    var billingVendor: Provider? = nil
    var upstreamModel: String? = nil
    var coupon: Coupon? = nil
    var model: String
    var maxRequests: Int?
    var usedRequests: Int
    var budgetMicrousd: Int64?
    var spentMicrousd: Int64
    var reservedMicrousd: Int64
    var expiresAt: String
    var trust: Bool
    var alertThresholdMicrousd: Int64?
    var spentUSD: String { String(format: "$%.2f", Double(spentMicrousd) / 1_000_000) }
    var accessPolicy: Policy {
        if trust { return Policy(mode: "trust", alertUSDPerDay: alertThresholdMicrousd.map { Double($0) / 1_000_000 }) }
        if let maxRequests { return Policy(mode: "count", remainingCount: maxRequests) }
        if let budgetMicrousd { return Policy(mode: "budget", remainingUSD: Double(budgetMicrousd) / 1_000_000) }
        return .once
    }
    enum CodingKeys: String, CodingKey { case blockedCalls = "blocked_30d"; case id, app, vendor, policy, coupon, kind, key; case clientLabel = "client_label"; case keyID = "key_id"; case billingVendor = "billing_vendor", upstreamModel = "upstream_model", createdAt = "created_at", lastUsedAt = "last_used_at", spentUSD = "spent_usd", requestCount = "request_count" }
    init(id: String, appID: String, appName: String, provider: Provider, model: String, maxRequests: Int?, usedRequests: Int, budgetMicrousd: Int64?, spentMicrousd: Int64, reservedMicrousd: Int64, expiresAt: String, trust: Bool, alertThresholdMicrousd: Int64?, coupon: Coupon? = nil) {
        self.id = id; self.appID = appID; self.appName = appName; self.provider = provider; self.model = model; self.maxRequests = maxRequests; self.usedRequests = usedRequests; self.budgetMicrousd = budgetMicrousd; self.spentMicrousd = spentMicrousd; self.reservedMicrousd = reservedMicrousd; self.expiresAt = expiresAt; self.trust = trust; self.alertThresholdMicrousd = alertThresholdMicrousd; self.coupon = coupon
    }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self); let app = try c.decode(WireApp.self, forKey: .app); let policy = try c.decode(WirePolicy.self, forKey: .policy)
        blockedCalls = try? c.decode(BlockedCalls.self, forKey: .blockedCalls)
        kind = try c.decodeIfPresent(String.self, forKey: .kind); clientLabel = try c.decodeIfPresent(String.self, forKey: .clientLabel)
        keyLabel = try c.decodeIfPresent(GrantKeyLabel.self, forKey: .key)
        keyID = try c.decodeIfPresent(String.self, forKey: .keyID)
        id = try c.decode(String.self, forKey: .id); appID = app.id ?? ""; appName = app.name; provider = try c.decode(Provider.self, forKey: .vendor); model = ""
        billingVendor = try c.decodeIfPresent(Provider.self, forKey: .billingVendor)
        coupon = try c.decodeIfPresent(Coupon.self, forKey: .coupon)
        trust = policy.mode == "trust"; maxRequests = policy.remainingCount; usedRequests = try c.decodeIfPresent(Int.self, forKey: .requestCount) ?? 0
        budgetMicrousd = try microUSD(policy.remainingUSD, decoder: decoder); spentMicrousd = try microUSD(c.decodeIfPresent(Double.self, forKey: .spentUSD), decoder: decoder) ?? 0
        reservedMicrousd = 0; expiresAt = policy.expiresAt ?? ""; alertThresholdMicrousd = try microUSD(policy.alertUSDPerDay, decoder: decoder)
    }
    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self); try c.encode(id, forKey: .id); try c.encode(provider, forKey: .vendor); try c.encode(appName, forKey: .app); try c.encode(spentUSD, forKey: .spentUSD); try c.encode(usedRequests, forKey: .requestCount); try c.encodeIfPresent(blockedCalls, forKey: .blockedCalls); try c.encodeIfPresent(kind, forKey: .kind); try c.encodeIfPresent(clientLabel, forKey: .clientLabel)
        try c.encodeIfPresent(coupon, forKey: .coupon)
    }
}

struct GrantKeyLabel: Codable {
    let id: String
    let name: String
    let vendor: Provider
    let last4: String
    let removed: Bool?
}

private struct WireApp: Decodable { let id: String?; let name: String }
private struct WirePolicy: Decodable {
    let mode: String
    let remainingCount: Int?
    let remainingUSD: Double?
    let alertUSDPerDay: Double?
    let expiresAt: String?
    enum CodingKeys: String, CodingKey { case mode, remainingCount = "remaining_count", remainingUSD = "remaining_usd", alertUSDPerDay = "alert_usd_per_day", expiresAt = "expires_at" }
}

private func microUSD(_ amount: Double?, decoder: Decoder) throws -> Int64? {
    guard let amount else { return nil }
    let scaled = (amount * 1_000_000).rounded()
    guard scaled.isFinite, scaled >= 0, scaled < Double(Int64.max) else {
        throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "USD amount is outside the supported range."))
    }
    return Int64(scaled)
}

indirect enum JSONValue: Codable, Equatable {
    case object([String: JSONValue]), array([JSONValue]), string(String), number(Decimal), bool(Bool), null
    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let v = try? c.decode(Bool.self) { self = .bool(v) }
        else if let v = try? c.decode(Decimal.self) { self = .number(v) }
        else if let v = try? c.decode(String.self) { self = .string(v) }
        else if let v = try? c.decode([String: JSONValue].self) { self = .object(v) }
        else { self = .array(try c.decode([JSONValue].self)) }
    }
    func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self { case .object(let v): try c.encode(v); case .array(let v): try c.encode(v); case .string(let v): try c.encode(v); case .number(let v): try c.encode(v); case .bool(let v): try c.encode(v); case .null: try c.encodeNil() }
    }
    var prettyPrinted: String {
        let encoder = JSONEncoder(); encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        guard let data = try? encoder.encode(self), let text = String(data: data, encoding: .utf8) else { return "{}" }
        return text
    }
}

struct Policy: Encodable {
    let mode: String
    var remainingCount: Int?
    var remainingUSD: Double?
    var alertUSDPerDay: Double?
    var expiresAt: String? = nil
    enum CodingKeys: String, CodingKey { case mode, expiresAt = "expires_at", remainingCount = "remaining_count", remainingUSD = "remaining_usd", alertUSDPerDay = "alert_usd_per_day" }
    static let once = Policy(mode: "ask")
}

enum AgentAccessRules {
    static func expiryDate(_ value: String) -> Date? {
        let formatter = ISO8601DateFormatter()
        if let date = formatter.date(from: value) { return date }
        formatter.formatOptions.insert(.withFractionalSeconds)
        return formatter.date(from: value)
    }

    static func isExpired(_ grant: GrantRecord, at date: Date = .now) -> Bool {
        guard grant.isAgent else { return false }
        guard let end = expiryDate(grant.expiresAt) else { return true }
        return end <= date
    }

    static func canChangeAccess(_ grant: GrantRecord, at date: Date = .now) -> Bool {
        grant.isAgent && !isExpired(grant, at: date)
    }

    static func canUseTrust(_ request: RequestRecord) -> Bool {
        request.grantKind == "app"
    }

    static func canReview(_ request: RequestRecord, grant: GrantRecord?, at date: Date = .now) -> Bool {
        guard request.grantKind == "agent", let grantID = request.grantID,
              let grant, grant.id == grantID else { return false }
        return canChangeAccess(grant, at: date)
    }

    static func canContinueApprovalAfterAuthentication(reviewed: RequestRecord, latest: RequestRecord, grant: GrantRecord?, at date: Date = .now) -> Bool {
        guard reviewed.id == latest.id, reviewed.grantID == latest.grantID,
              reviewed.grantKind == latest.grantKind, reviewed.provider == latest.provider,
              reviewed.model == latest.model, reviewed.estimatedCostMicrousd == latest.estimatedCostMicrousd,
              latest.status == "pending" else { return false }
        if latest.requiresFullReview {
            guard let reviewedPayload = reviewed.payload, reviewedPayload == latest.payload else { return false }
        }
        if latest.isAgent { return canReview(latest, grant: grant, at: date) }
        return true
    }

    static func pairCommand(for grant: GrantRecord) -> String? {
        guard grant.isAgent, ["openai", "openrouter", "gemini", "xai"].contains(grant.provider.rawValue) else { return nil }
        return "keyala-agent pair --vendor \(grant.provider.rawValue)"
    }
}

struct AccountProfile: Codable {
    let id: String
    let email: String
    var authProvider: String? = nil

    enum CodingKeys: String, CodingKey { case id, email; case authProvider = "auth_provider" }

    var displayEmail: String? { (email.hasSuffix("@apple.invalid") || email.hasSuffix("@google.invalid")) ? nil : email }
}

struct AccountDeletionRequest: Encodable {
    let confirm = "DELETE"
    var idToken: String? = nil
    var authorizationCode: String? = nil
    var password: String? = nil
    var email: String? = nil
    var passkey: PasskeyProof? = nil
    enum CodingKeys: String, CodingKey {
        case confirm, password, email, passkey
        case idToken = "id_token", authorizationCode = "authorization_code"
    }
}

struct AccountDeletionResult: Decodable {
    let deleted: Bool
    let appleRevoked: Bool?
    enum CodingKeys: String, CodingKey { case deleted; case appleRevoked = "apple_revoked" }
}

struct StopAllResult: Decodable {
    let requestsInFlight: Int
    enum CodingKeys: String, CodingKey { case requestsInFlight = "requests_in_flight" }
}

struct AuthenticatedSession: Codable {
    let sessionToken: String
    let user: AccountProfile

    enum CodingKeys: String, CodingKey { case user; case sessionToken = "session_token" }
}


struct AppPreferences {
    static let productionURL = "https://app.keyala.io"
    static let legacyProductionURL = "https://masterkey-prod-vkgm.onrender.com"
    static let stagingURL = "https://staging.keyala.io"
    static let legacyStagingURL = "https://masterkey-staging-vkgm.onrender.com"
    static let reviewURL = "https://keyala-review.onrender.com"

    // Keep exact same-service aliases for the first custom-domain release only.
    static func builtInURL(for value: String) -> String? {
        guard let url = URLComponents(string: value), url.scheme?.lowercased() == "https",
              url.user == nil, url.password == nil, url.port == nil,
              url.query == nil, url.fragment == nil, url.path.isEmpty || url.path == "/",
              let host = url.host?.lowercased() else { return nil }
        switch "https://" + host {
        case productionURL, legacyProductionURL: return productionURL
        case stagingURL, legacyStagingURL: return stagingURL
        case reviewURL: return reviewURL
        default: return nil
        }
    }
    let serverURL: String
    let sampleData: Bool
    let developerOptions: Bool

    static func load(_ defaults: UserDefaults) -> AppPreferences {
        let saved = defaults.string(forKey: "serverURL")?.trimmingCharacters(in: .whitespacesAndNewlines)
        let usable = saved.flatMap { value -> String? in
            guard value != "https://localhost:8443", let url = URLComponents(string: value),
                  let host = url.host, !host.isEmpty, url.user == nil, url.password == nil,
                  url.query == nil, url.fragment == nil,
                  url.scheme?.lowercased() == "https" || (url.scheme?.lowercased() == "http" && ["localhost", "127.0.0.1", "::1"].contains(host.lowercased())) else { return nil }
            return value
        }
        let server = usable.map { builtInURL(for: $0) ?? $0 } ?? productionURL
        if let usable, usable != server { defaults.set(server, forKey: "serverURL") }
        // The old demoMode default was on; only the new explicit setting enables sample data.
        let sample = defaults.bool(forKey: "developerSampleData")
        return AppPreferences(serverURL: server, sampleData: sample,
                              developerOptions: defaults.bool(forKey: "developerOptions") || server != productionURL || sample)
    }
}

enum PairingLink {
    static func edited(_ value: String, server: String) -> String {
        var raw = value.trimmingCharacters(in: .whitespacesAndNewlines)
        if raw.uppercased().hasPrefix("KY-") {
            let rest = String(raw.dropFirst(3)).trimmingCharacters(in: .whitespacesAndNewlines)
            if rest.contains("://") || rest.uppercased().hasPrefix("KY-") || rest.hasPrefix("KC-") { raw = rest }
        }
        if raw.contains("://") {
            guard matchesServer(raw, activeServer: server), let parsed = code(from: raw) else { return raw }
            return parsed
        }
        let compact = raw.filter { !$0.isWhitespace }
        return compact.hasPrefix("KC-") ? compact : compact.uppercased()
    }

    static func code(from text: String) -> String? {
        let input = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let normalized = input.uppercased()
        if normalized.range(of: "^KY-([A-Z0-9]{4}|[A-Z0-9]{8})$", options: .regularExpression) != nil { return normalized }
        guard let components = URLComponents(string: input),
              components.user == nil, components.password == nil, components.port == nil,
              components.query == nil, components.fragment == nil,
              components.percentEncodedPath == components.path else { return nil }
        let path: String
        if components.scheme?.lowercased() == "keyala", components.host?.lowercased() == "connect" {
            path = components.path
        } else if serverURL(from: input) != nil, components.path.hasPrefix("/connect/") {
            path = String(components.path.dropFirst("/connect".count))
        } else { return nil }
        guard path.uppercased().range(of: "^/KY-([A-Z0-9]{4}|[A-Z0-9]{8})$", options: .regularExpression) != nil else { return nil }
        return String(path.dropFirst()).uppercased()
    }

    static func matchesServer(_ text: String, activeServer: String) -> Bool {
        guard let server = serverURL(from: text) else { return true }
        return server == (AppPreferences.builtInURL(for: activeServer) ?? activeServer)
    }

    static func serverURL(from text: String) -> String? {
        guard let url = URLComponents(string: text), url.scheme?.lowercased() == "https",
              url.user == nil, url.password == nil, url.port == nil, let host = url.host?.lowercased() else { return nil }
        let server = "https://" + host
        return AppPreferences.builtInURL(for: server)
    }
}

enum CouponLink {
    static func isCode(_ text: String) -> Bool {
        text.range(of: #"\AKC-[A-Za-z0-9_-]{22}\z"#, options: .regularExpression) != nil
    }

    static func code(from text: String) -> String? {
        let input = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if isCode(input) { return input }
        guard let url = URLComponents(string: input), url.user == nil, url.password == nil,
              url.query == nil, url.fragment == nil, url.percentEncodedPath == url.path else { return nil }
        let code: String
        if url.scheme?.lowercased() == "keyala", url.host?.lowercased() == "coupon", url.port == nil {
            code = String(url.path.dropFirst())
        } else if url.scheme?.lowercased() == "https", let host = url.host, !host.isEmpty, url.path.hasPrefix("/coupon/") {
            code = String(url.path.dropFirst("/coupon/".count))
        } else { return nil }
        return isCode(code) ? code : nil
    }

    static func matchesServer(_ text: String, activeServer: String) -> Bool {
        guard let link = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)), link.scheme?.lowercased() == "https" else { return true }
        guard let server = URLComponents(string: activeServer), server.scheme?.lowercased() == "https" else { return false }
        return link.host?.lowercased() == server.host?.lowercased() && (link.port ?? 443) == (server.port ?? 443)
    }
}


struct KeyEnrollment: Decodable {
    let id: String
    let vendor: Provider
    let status: String
    let last4: String?
    let currentLast4: String?
    let expiresAt: String

    enum CodingKeys: String, CodingKey {
        case id, vendor, status, last4
        case currentLast4 = "current_last4", expiresAt = "expires_at"
    }

    var isExpired: Bool {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let fractional = formatter.date(from: expiresAt)
        formatter.formatOptions = [.withInternetDateTime]
        guard let date = fractional ?? formatter.date(from: expiresAt) else { return true }
        return date <= Date()
    }
    var canClaim: Bool { status == "pending" && !isExpired }
    var canConfirm: Bool { status == "submitted" && last4?.count == 4 && !isExpired }
    var shouldPoll: Bool { status == "claimed" && !isExpired }
}

enum EnrollmentLink {
    static func id(from text: String) -> String? {
        guard let url = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              url.user == nil, url.password == nil, url.port == nil, url.query == nil, url.fragment == nil,
              url.percentEncodedPath == url.path else { return nil }
        let path: String
        if url.scheme?.lowercased() == "keyala", url.host?.lowercased() == "enroll" {
            path = url.path
        } else if PairingLink.serverURL(from: text) != nil, url.path.hasPrefix("/enroll/") {
            path = String(url.path.dropFirst("/enroll".count))
        } else { return nil }
        guard path.range(of: "^/en_[A-Za-z0-9_-]{22}$", options: .regularExpression) != nil else { return nil }
        return String(path.dropFirst())
    }
}

struct OpenRouterAuthorization: Decodable {
    let flowID: String
    let authURL: URL
    let expiresAt: String
    enum CodingKeys: String, CodingKey { case flowID = "flow_id", authURL = "auth_url", expiresAt = "expires_at" }

    func validatedURL(callbackURL: URL, allowMock: Bool) throws -> URL {
        guard flowID.range(of: "^of_[A-Za-z0-9_-]{22}$", options: .regularExpression) != nil,
              let url = URLComponents(url: authURL, resolvingAgainstBaseURL: false),
              url.user == nil, url.password == nil, url.fragment == nil,
              let items = url.queryItems, items.allSatisfy({ $0.value != nil }),
              Set(items.map(\.name)).count == items.count else { throw APIError.invalidResponse }
        let query = Dictionary(uniqueKeysWithValues: items.map { ($0.name, $0.value!) })
        guard let state = query["state"], state.range(of: "^[A-Za-z0-9_-]{22}$", options: .regularExpression) != nil else { throw APIError.invalidResponse }
        if url.scheme == "https", url.host == "openrouter.ai", url.port == nil, url.path == "/auth" {
            guard query["callback_url"] == callbackURL.absoluteString,
                  query["code_challenge_method"] == "S256",
                  query["code_challenge"]?.range(of: "^[A-Za-z0-9_-]{43}$", options: .regularExpression) != nil,
                  Set(query.keys).isSubset(of: ["callback_url", "code_challenge", "code_challenge_method", "state", "key_label", "limit", "expiration"]) else { throw APIError.invalidResponse }
            return authURL
        }
        guard allowMock, url.scheme == callbackURL.scheme, url.host == callbackURL.host, url.port == callbackURL.port,
              url.path == callbackURL.deletingLastPathComponent().appendingPathComponent("mock").path,
              Set(query.keys) == ["state"] else { throw APIError.invalidResponse }
        return authURL
    }

}

struct OpenRouterFlow: Decodable {
    let flowID: String
    let provider: Provider
    let status: String
    let reason: String?
    let lastFour: String?
    let keyID: String?
    enum CodingKeys: String, CodingKey { case keyID = "key_id"; case flowID = "flow_id", provider, status, reason; case lastFour = "last4" }

    func confirmedKey(in keys: [KeyRecord], expectedFlowID: String) -> KeyRecord? {
        guard flowID == expectedFlowID, provider == .openRouter, status == "saved", let keyID else { return nil }
        return keys.first(where: { $0.provider == .openRouter && $0.id == keyID })
    }
}

enum OpenRouterCallback {
    static func validate(_ url: URL, expectedFlowID: String) throws {
        guard let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.scheme == "keyala", parts.host == "oauth", parts.path == "/openrouter",
              parts.percentEncodedPath == parts.path, parts.user == nil, parts.password == nil,
              parts.port == nil, parts.fragment == nil, let items = parts.queryItems,
              items.allSatisfy({ $0.value != nil }), Set(items.map(\.name)).count == items.count else { throw APIError.invalidResponse }
        let query = Dictionary(uniqueKeysWithValues: items.map { ($0.name, $0.value!) })
        guard Set(query.keys).isSubset(of: ["status", "reason", "flow"]),
              (query["status"] == "ok" || query["status"] == "error"),
              query["flow"] == expectedFlowID || (query["flow"] == nil && query["status"] == "error") else { throw APIError.invalidResponse }
    }
}

struct RequestMessage: Identifiable {
    let id: Int
    let role: String
    let text: String
}

extension RequestRecord {
    var canApproveWithSwipe: Bool {
        !requiresFullReview && status == "pending" && payload != nil && (0...50_000).contains(estimatedCostMicrousd)
    }
    var readableMessages: [RequestMessage] {
        guard case .object(let body)? = payload else { return [] }
        func content(_ value: JSONValue) -> String {
            if case .string(let text) = value { return text }
            if case .array(let parts) = value {
                return parts.map { part in
                    if case .object(let block) = part, case .string(let text)? = block["text"] { return text }
                    return part.prettyPrinted
                }.joined(separator: "\n\n")
            }
            return value.prettyPrinted
        }
        var messages: [RequestMessage] = []
        if let system = body["system"] { messages.append(.init(id: messages.count, role: "System", text: content(system))) }
        let responses = provider.rawValue == "xai"
        if responses, let instructions = body["instructions"] {
            messages.append(.init(id: messages.count, role: "System", text: content(instructions)))
        }
        if responses, case .string(let input)? = body["input"] {
            messages.append(.init(id: messages.count, role: "User", text: input))
        }
        if case .array(let rows)? = body[responses ? "input" : "messages"] {
            for row in rows {
                guard case .object(let message) = row else {
                    messages.append(.init(id: messages.count, role: "Message", text: row.prettyPrinted)); continue
                }
                var role = "Message"
                if case .string(let value)? = message["role"] { role = value.capitalized }
                if case .string(let name)? = message["name"] { role += " / " + name }
                messages.append(.init(id: messages.count, role: role, text: message["content"].map(content) ?? row.prettyPrinted))
            }
        }
        return messages
    }

    var xaiAnswer: String? {
        guard provider.rawValue == "xai", case .object(let body)? = response,
              case .array(let output)? = body["output"] else { return nil }
        var texts: [String] = []
        for case .object(let item) in output {
            guard case .array(let parts)? = item["content"] else { continue }
            for case .object(let part) in parts {
                if case .string("output_text")? = part["type"], case .string(let text)? = part["text"] {
                    texts.append(text)
                }
            }
        }
        return texts.isEmpty ? nil : texts.joined(separator: "\n\n")
    }
}

enum SupportContact {
    static let email = "support@keyala.io"
    static let mailURL = URL(string: "mailto:support@keyala.io?subject=Keyala%20support")!
}

enum AppLanguage: String, CaseIterable, Identifiable {
    case system, english = "en", traditionalChinese = "zh-Hant", japanese = "ja"
    var id: String { rawValue }
    var title: String {
        switch self {
        case .system: localized("Follow system")
        case .english: "English"
        case .traditionalChinese: "繁體中文"
        case .japanese: "日本語"
        }
    }
    static var selected: Self {
        Self(rawValue: UserDefaults.standard.string(forKey: "appLanguage") ?? "system") ?? .system
    }
    var localization: String {
        self == .system
            ? Bundle.preferredLocalizations(from: ["en", "zh-Hant", "ja"], forPreferences: Locale.preferredLanguages).first ?? "en"
            : rawValue
    }
    var locale: Locale { self == .system ? .current : Locale(identifier: rawValue) }
}

func localized(_ key: String) -> String {
    guard let path = Bundle.main.path(forResource: AppLanguage.selected.localization, ofType: "lproj"),
          let bundle = Bundle(path: path) else { return key }
    return bundle.localizedString(forKey: key, value: key, table: nil)
}

func localized(_ key: String, locale: Locale) -> String {
    let language = Bundle.preferredLocalizations(from: ["en", "zh-Hant", "ja"], forPreferences: [locale.identifier]).first ?? "en"
    guard let path = Bundle.main.path(forResource: language, ofType: "lproj"), let bundle = Bundle(path: path) else { return key }
    return bundle.localizedString(forKey: key, value: key, table: nil)
}


struct WebLoginPreview: Decodable {
    let browser: String?
    let country: String?
    let createdAt: String
    let expiresAt: String
    let status: String
    enum CodingKeys: String, CodingKey {
        case country, status
        case browser = "user_agent"
        case createdAt = "created_at", expiresAt = "expires_at"
    }
    var canApprove: Bool { isPending(at: Date()) }
    func isPending(at now: Date) -> Bool {
        let parser = ISO8601DateFormatter()
        parser.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let fractional = parser.date(from: expiresAt)
        parser.formatOptions = [.withInternetDateTime]
        guard let expires = fractional ?? parser.date(from: expiresAt) else { return false }
        return status == "pending" && expires > now
    }
}

enum WebLoginLink {
    static func id(from text: String) -> String? {
        guard let url = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              url.user == nil, url.password == nil, url.port == nil,
              url.query == nil, url.fragment == nil, url.percentEncodedPath == url.path else { return nil }
        let path: String
        if url.scheme?.lowercased() == "keyala", url.host?.lowercased() == "login" { path = url.path }
        else if PairingLink.serverURL(from: text) != nil, url.path.hasPrefix("/login/") {
            path = String(url.path.dropFirst("/login".count))
        } else { return nil }
        guard path.range(of: "^/wl_[A-Za-z0-9_-]{22}$", options: .regularExpression) != nil else { return nil }
        return String(path.dropFirst())
    }
}

extension Data {
    var base64URL: String { base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "") }
    init?(base64URL: String) {
        guard !base64URL.isEmpty, base64URL.utf8.allSatisfy({ (65...90).contains($0) || (97...122).contains($0) || (48...57).contains($0) || $0 == 45 || $0 == 95 }) else { return nil }
        let padded = base64URL.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/") + String(repeating: "=", count: (4 - base64URL.count % 4) % 4)
        self.init(base64Encoded: padded)
        guard self.base64URL == base64URL else { return nil }
    }
}

struct PasskeyCredential {
    let id: String
    let response: Response
    struct Response {
        let clientDataJSON: String
        var attestationObject: String? = nil
        var authenticatorData: String? = nil
        var signature: String? = nil
        var userHandle: String? = nil
    }
}

struct FreshIdentity: Encodable {
    var idToken: String? = nil
    var password: String? = nil
    var email: String? = nil
    var passkey: PasskeyProof? = nil
    enum CodingKeys: String, CodingKey { case password, email, passkey; case idToken = "id_token" }
}

struct PasskeyCreationOptions: Decodable {
    let challengeID: String
    let challenge: String
    let rpID: String
    let userID: String
    let userName: String
    let excludeCredentials: [String]
    enum CodingKeys: String, CodingKey {
        case challengeID = "challenge_id", challenge, rpID = "rp_id", userID = "user_id", userName = "user_name", excludeCredentials = "exclude_credentials"
    }
}
struct PasskeyRequestOptions: Decodable {
    let challengeID: String
    let challenge: String
    let rpID: String
    enum CodingKeys: String, CodingKey { case challengeID = "challenge_id", challenge, rpID = "rp_id" }
}

// Do not let server metadata request a credential for a different service.
func validatedPasskeyData(rpID: String, challenge: String, serverURL: String) throws -> Data {
    guard let server = URLComponents(string: serverURL), server.scheme == "https",
          server.user == nil, server.password == nil, server.query == nil, server.fragment == nil,
          let host = server.host?.lowercased(), rpID == host,
          let bytes = Data(base64URL: challenge), (16...1024).contains(bytes.count) else { throw APIError.invalidResponse }
    return bytes
}

struct AuthenticationMethods: Decodable {
    let google: Bool
    let passkeys: Bool
    let passkeyRPID: String?
    let password: Bool?

    func supportsPasswordSignIn(on server: String) -> Bool {
        // Deployed built-in servers may still omit the capability flag.
        guard AppPreferences.builtInURL(for: server) != nil else { return false }
        return password ?? true
    }

    enum CodingKeys: String, CodingKey { case google, passkeys, password; case passkeyRPID = "passkey_rp_id" }
}
struct PasskeyProof: Encodable {
    let challengeID: String
    let credentialID: String
    let clientDataJSON: String
    let attestationObject: String?
    let authenticatorData: String?
    let signature: String?
    let userHandle: String?
    init(challengeID: String, credential: PasskeyCredential) {
        self.challengeID = challengeID
        credentialID = credential.id
        clientDataJSON = credential.response.clientDataJSON
        attestationObject = credential.response.attestationObject
        authenticatorData = credential.response.authenticatorData
        signature = credential.response.signature
        userHandle = credential.response.userHandle
    }
    enum CodingKeys: String, CodingKey {
        case challengeID = "challenge_id", credentialID = "credential_id", clientDataJSON = "client_data_json", attestationObject = "attestation_object", authenticatorData = "authenticator_data", signature, userHandle = "user_handle"
    }
}
struct PasskeyRecord: Decodable, Identifiable {
    let id: String
    let name: String
    let createdAt: String
    var lastUsedAt: String? = nil
    enum CodingKeys: String, CodingKey { case id, name; case createdAt = "created_at", lastUsedAt = "last_used_at" }
}

struct GoogleSignInAttempt {
    // Public OAuth metadata for the shipping iOS bundle; no client secret belongs in an app.
    static let clientID = "646877252874-cvebf2bup7d47m7ggvnlc5og7i6fei2a.apps.googleusercontent.com"
    static let callbackScheme = "com.googleusercontent.apps.646877252874-cvebf2bup7d47m7ggvnlc5og7i6fei2a"
    static let redirectURI = callbackScheme + ":/oauthredirect"
    let verifier: String
    let state: String
    let nonce: String
    let challenge: String
    func authorizationURL(reauthenticate: Bool) -> URL {
        var url = URLComponents(string: "https://accounts.google.com/o/oauth2/v2/auth")!
        url.queryItems = [
            URLQueryItem(name: "client_id", value: Self.clientID),
            URLQueryItem(name: "redirect_uri", value: Self.redirectURI),
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "scope", value: "openid email"),
            URLQueryItem(name: "state", value: state),
            URLQueryItem(name: "nonce", value: nonce),
            URLQueryItem(name: "code_challenge", value: challenge),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
            URLQueryItem(name: "prompt", value: "select_account")
        ]
        if reauthenticate { url.queryItems?.append(URLQueryItem(name: "max_age", value: "0")) }
        return url.url!
    }
    func code(from callback: URL) throws -> String {
        guard let parts = URLComponents(url: callback, resolvingAgainstBaseURL: false),
              parts.scheme == Self.callbackScheme, parts.host == nil, parts.path == "/oauthredirect",
              parts.user == nil, parts.password == nil, parts.port == nil, parts.fragment == nil,
              let items = parts.queryItems, Set(items.map(\.name)).count == items.count,
              items.first(where: { $0.name == "state" })?.value == state else { throw APIError.invalidResponse }
        if let error = items.first(where: { $0.name == "error" })?.value {
            if error == "access_denied" { throw CancellationError() }
            throw APIError.http(0, localized("Google sign-in could not finish. Please try again."))
        }
        guard let code = items.first(where: { $0.name == "code" })?.value, !code.isEmpty else { throw APIError.invalidResponse }
        return code
    }
    func validateNonce(idToken: String) throws {
        let pieces = idToken.split(separator: ".", omittingEmptySubsequences: false)
        guard pieces.count == 3, let payload = Data(base64URL: String(pieces[1])),
              let claims = try? JSONSerialization.jsonObject(with: payload) as? [String: Any],
              claims["nonce"] as? String == nonce, claims["aud"] as? String == Self.clientID else { throw APIError.invalidResponse }
        // The backend verifies Google's signature, issuer, audience and expiry before creating a session.
    }
}

// KEYALA-28: metadata only; provider secrets and request content never enter these reports.
struct UsagePeriod: Codable, Equatable {
    var from: String
    var to: String
    var timezone: String = "UTC"
    static func days(_ count: Int, now: Date = Date()) -> UsagePeriod {
        var calendar = Calendar(identifier: .gregorian); calendar.timeZone = TimeZone(secondsFromGMT: 0)!
        let tomorrow = calendar.date(byAdding: .day, value: 1, to: calendar.startOfDay(for: now))!
        let start = calendar.date(byAdding: .day, value: -count, to: tomorrow)!
        return UsagePeriod(from: dateString(start), to: dateString(tomorrow))
    }
    static func dateString(_ date: Date) -> String {
        let format = DateFormatter(); format.calendar = Calendar(identifier: .gregorian); format.locale = Locale(identifier: "en_US_POSIX"); format.timeZone = TimeZone(secondsFromGMT: 0); format.dateFormat = "yyyy-MM-dd"
        return format.string(from: date)
    }
}

struct UsageStats: Codable {
    var requests: Int = 0
    var completed: Int = 0
    var failed: Int = 0
    var denied: Int = 0
    var expired: Int = 0
    var uncertain: Int = 0
    var pending: Int = 0
    var unmetered: Int = 0
    var costMicro: Int64?
    var costUSD: Double?
    var inputTokens: Int64? = nil
    var outputTokens: Int64? = nil
    enum CodingKeys: String, CodingKey { case requests, completed, failed, denied, expired, uncertain, pending, unmetered; case costMicro = "cost_micro", costUSD = "cost_usd", inputTokens = "input_tokens", outputTokens = "output_tokens" }
}

struct UsagePoint: Decodable, Identifiable {
    var date: String
    var stats: UsageStats
    var id: String { date }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: DateKey.self); date = try c.decode(String.self, forKey: .date)
        stats = try UsageStats(from: decoder)
    }
    enum DateKey: String, CodingKey { case date }
}
struct UsageGroup: Decodable, Identifiable {
    var id: String?
    var label: String
    var vendor: String?
    var totals: UsageStats
    var series: [UsagePoint]
}
struct UsageReport: Decodable {
    var period: UsagePeriod
    var generatedAt: String
    var source: String
    var bucket: String
    var totals: UsageStats
    var series: [UsagePoint]
    var groups: [UsageGroup]
    var unattributed: UsageStats
    enum CodingKeys: String, CodingKey { case period, source, bucket, totals, series, groups, unattributed; case generatedAt = "generated_at" }
}
struct StatementScope: Codable, Equatable {
    var type: String = "all"
    var id: String? = nil
    var label: String? = nil
}
struct StatementDraft: Encodable {
    var period: UsagePeriod
    var scope: StatementScope = StatementScope()
    var appIDs: [String] = []
    var formats: [String] = ["pdf", "csv"]
    var language: String = "en"
    var granularity: String = "key_app_model"
    var userLabel: String? = nil
    enum CodingKeys: String, CodingKey { case period, scope, formats, language, granularity; case appIDs = "app_ids", userLabel = "user_label" }
    // The POST contract accepts period and scope selectors only, not response metadata.
    func encode(to encoder: Encoder) throws {
        struct Period: Encodable { let from: String; let to: String }
        struct Scope: Encodable { let type: String; let id: String? }
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(Period(from: period.from, to: period.to), forKey: .period)
        try c.encode(Scope(type: scope.type, id: scope.id), forKey: .scope)
        try c.encode(appIDs, forKey: .appIDs); try c.encode(formats, forKey: .formats); try c.encode(language, forKey: .language); try c.encode(granularity, forKey: .granularity); try c.encodeIfPresent(userLabel, forKey: .userLabel)
    }
}
struct StatementApp: Decodable, Identifiable {
    var id: String
    var name: String
    var deleted: Bool
    var requests: Int?
    var metered: Int?
    var unmetered: Int?
    var uncertain: Int?
    var costMicro: Int64?
    var costUSD: Double?
    enum CodingKeys: String, CodingKey { case id, name, deleted, requests, metered, unmetered, uncertain; case costMicro = "cost_micro", costUSD = "cost_usd" }
}
struct StatementOptionTotals: Decodable {
    var requests: Int
    var metered: Int
    var unmetered: Int
    var uncertain: Int
    var costMicro: Int64?
    var costUSD: Double?
    enum CodingKeys: String, CodingKey { case requests, metered, unmetered, uncertain; case costMicro = "cost_micro", costUSD = "cost_usd" }
}
struct StatementOptions: Decodable {
    var apps: [StatementApp]
    var totals: StatementOptionTotals
}
struct StatementTotals: Decodable {
    var requests: Int
    var metered: Int
    var unmetered: Int
    var uncertain: Int
    var failed: Int
    var denied: Int
    var expired: Int
    var knownCostMicro: Int64
    var knownCostUSD: Double
    var feeMicro: Int64
    var feeUSD: Double
    enum CodingKeys: String, CodingKey { case requests, metered, unmetered, uncertain, failed, denied, expired; case knownCostMicro = "known_cost_micro", knownCostUSD = "known_cost_usd", feeMicro = "fee_micro", feeUSD = "fee_usd" }
}
struct StatementFile: Decodable, Identifiable {
    var format: String
    var filename: String
    var contentType: String
    var bytes: Int
    var sha256: String
    var id: String { format }
    enum CodingKeys: String, CodingKey { case format, filename, bytes, sha256; case contentType = "content_type" }
}
struct StatementRecord: Decodable, Identifiable {
    var id: String
    var number: String?
    var status: String
    var createdAt: String
    var issuedAt: String
    var expiresAt: String
    var period: UsagePeriod
    var provisional: Bool
    var scope: StatementScope
    var appIDs: [String]
    var apps: [StatementApp]
    var formats: [String]
    var language: String
    var granularity: String
    var userLabel: String?
    var priceVersion: String
    var totals: StatementTotals
    var files: [StatementFile]
    enum CodingKeys: String, CodingKey { case id, number, status, period, provisional, scope, apps, formats, language, granularity, totals, files; case createdAt = "created_at", issuedAt = "issued_at", expiresAt = "expires_at", appIDs = "app_ids", userLabel = "user_label", priceVersion = "price_version" }
}
struct StatementPage: Decodable {
    var items: [StatementRecord]
    var nextCursor: String?
    enum CodingKeys: String, CodingKey { case items; case nextCursor = "next_cursor" }
}

struct UsageConnection: Decodable, Identifiable {
    enum Scope: String, Decodable { case key, account }

    let id: String
    let keyID: String
    let vendor: Provider
    let keyName: String
    let keyLast4: String
    let scope: Scope
    let createdAt: String
    var latest: ProviderUsageSnapshot?

    enum CodingKeys: String, CodingKey {
        case id, vendor, scope, latest
        case keyID = "key_id", keyName = "key_name", keyLast4 = "key_last4", createdAt = "created_at"
    }
}

struct ProviderUsageSnapshot: Decodable {
    enum Unit: String, Decodable { case usd, characters }

    let syncedAt: String
    let periodStart: String?
    let periodEnd: String?
    let unit: Unit
    let used: Decimal?
    let limit: Decimal?
    let remaining: Decimal?
    let resetAt: String?
    let source: String

    func isStale(at now: Date) -> Bool {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions.insert(.withFractionalSeconds)
        let fractional = formatter.date(from: syncedAt)
        formatter.formatOptions.remove(.withFractionalSeconds)
        guard let date = fractional ?? formatter.date(from: syncedAt) else { return true }
        return now.timeIntervalSince(date) > 86_400
    }

    enum CodingKeys: String, CodingKey {
        case syncedAt = "synced_at", periodStart = "period_start", periodEnd = "period_end"
        case unit, used, limit, remaining, resetAt = "reset_at", source
    }
}

struct InboxSummary: Decodable {
    let pendingCount: Int
    let asOf: String
    enum CodingKeys: String, CodingKey { case pendingCount = "pending_count", asOf = "as_of" }
}

/// A single in-memory snapshot. Never retain a raw server error or URL.
struct ReportContext: Identifiable {
    let id = UUID()
    let category: String
    let requestID: String?
    init(status: String? = nil, error: String? = nil, id: String? = nil) {
        let source: String? = ["failed", "expired", "uncertain", "denied", "completed"].first { $0 == status }
        let known = ["no_key", "upstream_error", "upstream_unreachable", "keyala_uncertain", "network_error",
                     "invalid_key", "invalid_link", "coupon_expired", "coupon_not_found", "invalid_response",
                     "unauthorized", "http_400", "http_401", "http_403", "http_404", "http_409", "http_429", "http_500", "http_503",
            "http_402", "http_422", "http_502", "http_504", "trust_not_allowed", "coupon_revoked",
            "invalid_server", "logout_unconfirmed", "error_generic", "no_credentials", "request_in_flight",
            "coupon_exhausted", "coupon_claim_limit", "coupon_model_not_allowed", "coupon_policy_required"]
        let code: String? = known.first { $0 == error }
        category = [source, code].compactMap { $0 }.joined(separator: "/")
        requestID = id.flatMap { $0.count == 20 && $0.range(of: "^req_[A-Za-z0-9_-]{16}$", options: .regularExpression) != nil ? $0 : nil }
    }

    func diagnostics(server: String, demo: Bool, device: String, date: Date) -> String {
        let environment = switch server {
        case AppPreferences.productionURL, AppPreferences.legacyProductionURL: "production"
        case AppPreferences.stagingURL, AppPreferences.legacyStagingURL: "staging"
        case AppPreferences.reviewURL: "review"
        default: "custom"
        }
        let bundle = Bundle.main
        let version = bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"
        let build = bundle.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "?"
        let formatter = ISO8601DateFormatter()
        formatter.timeZone = .current
        return """
        Keyala \(version) (\(build)) / \(demo ? "demo" : environment)
        \(device) / \(AppLanguage.selected.localization)
        \(formatter.string(from: date))
        \(category.isEmpty ? "general" : category)
        """
    }

    func body(notes: String, diagnostics: String?, includeID: Bool) -> String {
        [notes, diagnostics, includeID ? requestID : nil].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "\n\n")
    }
}
