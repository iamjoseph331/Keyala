import Foundation

struct SuccessNotice: Identifiable, Equatable {
    let id = UUID()
    let message: String
}

struct ProviderWatchlist: Codable, Equatable {
    var order = ["openai", "anthropic", "openrouter"]
    var hidden: [String] = []

    init() {}

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        // Decode through Provider so legacy IDs migrate in both preferences.
        order = try values.decode([Provider].self, forKey: .order).map(\.rawValue)
        hidden = try values.decode([Provider].self, forKey: .hidden).map(\.rawValue)
    }

    func visible(keyVendors: [String]) -> [String] {
        var seen = Set<String>()
        let keyed = Set(keyVendors)
        return (order + ["openai", "anthropic", "openrouter"] + keyVendors.sorted()).filter {
            seen.insert($0).inserted && (!hidden.contains($0) || keyed.contains($0))
        }
    }

    mutating func add(_ id: String) {
        hidden.removeAll { $0 == id }
        if !order.contains(id) { order.append(id) }
    }

    mutating func hide(_ id: String, keyVendors: [String]) {
        guard !keyVendors.contains(id) else { return }
        if !hidden.contains(id) { hidden.append(id) }
    }

    mutating func move(_ id: String, by offset: Int, keyVendors: [String]) {
        var rows = visible(keyVendors: keyVendors)
        guard let index = rows.firstIndex(of: id), rows.indices.contains(index + offset) else { return }
        rows.swapAt(index, index + offset)
        order = rows + order.filter { !rows.contains($0) }
    }
}

struct R6UsageAmount: Equatable {
    let micro: Int64?
    let partial: Bool
    init(_ stats: UsageStats?) {
        micro = stats?.costMicro ?? (stats?.requests == 0 ? 0 : nil)
        partial = (stats?.unmetered ?? 0) > 0 || (stats?.uncertain ?? 0) > 0
    }
}

// One local preference shared by Keys and every usage scope.
enum UsageDisplayMode: String, CaseIterable {
    case money, usage
    static let storageKey = "usageDisplayMode.v1"
    var title: String { self == .money ? "Cost (USD)" : "Tokens used" }
    var unit: String { self == .money ? "USD" : "Tokens" }
    var label: String { self == .money ? "Calculated usage" : "Tokens" }

    func amount(_ stats: UsageStats?) -> Int64? {
        guard let stats else { return nil }
        if self == .money { return stats.costMicro }
        guard let input = stats.inputTokens, let output = stats.outputTokens,
              input >= 0, output >= 0 else { return nil }
        let sum = input.addingReportingOverflow(output)
        return sum.overflow ? nil : sum.partialValue
    }

    func chartValue(_ stats: UsageStats) -> Double? {
        amount(stats).map { Double($0) / (self == .money ? 1_000_000 : 1) }
    }

    func isPartial(_ stats: UsageStats?) -> Bool {
        guard let stats else { return false }
        return stats.unmetered > 0 || stats.uncertain > 0
            || (self == .usage && stats.requests > 0 && amount(stats) == nil)
    }
}

enum KeySetupMethod: String, CaseIterable {
    case paste, computer, signIn
    static func available(provider: Provider, capabilities: [String]) -> [Self] {
        guard capabilities.contains("key_check") else { return [] }
        var methods: [Self] = [.paste]
        if capabilities.contains("proxy") { methods.append(.computer) }
        if provider == .openRouter, capabilities.contains("oauth") { methods.append(.signIn) }
        return methods
    }
}

enum NoticeArea { case keys, requests, account, notifications, developer }

extension GrantRecord {
    func needsKey(in keys: [KeyRecord]) -> Bool {
        coupon == nil && !keys.contains { $0.id == keyID && $0.status == "active" }
    }
}

enum MainTabSwipe {
    static func destination(from tab: Int, horizontal: Double, vertical: Double) -> Int? {
        guard (0...3).contains(tab), abs(horizontal) >= 90,
              abs(horizontal) > abs(vertical) * 2 else { return nil }
        let destination = tab + (horizontal < 0 ? 1 : -1)
        return (0...3).contains(destination) ? destination : nil
    }
}

struct ProviderRemoval: Identifiable {
    let id = UUID()
    let provider: Provider
    let keys: [KeyRecord]
    let generation: Int

    func confirms(_ input: String) -> Bool {
        input.trimmingCharacters(in: .whitespacesAndNewlines).caseInsensitiveCompare(provider.title) == .orderedSame
    }
    func containsUnexpectedKeys(_ current: [KeyRecord]) -> Bool {
        let confirmed = Set(keys.map(\.id))
        return current.contains { $0.provider == provider && $0.status == "active" && !confirmed.contains($0.id) }
    }
}

enum ProviderRemovalError: LocalizedError {
    case keysChanged
    var errorDescription: String? {
        localized("The keys for this provider changed. Close this screen and review them before trying again.")
    }
}
