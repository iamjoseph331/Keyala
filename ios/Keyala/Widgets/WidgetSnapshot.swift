import Foundation

struct WidgetSnapshot: Codable, Equatable {
    struct ProviderTotal: Codable, Equatable {
        let id: String
        let costMicro: Int64
    }

    let spendingAsOf: Date
    let pendingAsOf: Date
    let totalMicro: Int64?
    let topProvider: ProviderTotal?
    let otherCount: Int
    let otherMicro: Int64?
    let dailyMicro: [Int64?]
    let unmetered: Int
    let uncertain: Int
    let pendingCount: Int
    let language: String
    private static let providerIDs: Set<String> = ["openai", "anthropic", "openrouter", "other"]

    static func breakdown(total: Int64?, groups: [(id: String, costMicro: Int64?)])
        -> (top: ProviderTotal?, otherCount: Int, otherMicro: Int64?)? {
        var known = groups.compactMap { group -> ProviderTotal? in
            guard let amount = group.costMicro else { return nil }
            return ProviderTotal(id: group.id, costMicro: amount)
        }
        known.sort { first, second in
            if first.costMicro == second.costMicro { return first.id < second.id }
            return first.costMicro > second.costMicro
        }
        if known.isEmpty {
            guard total == nil else { return nil }
            return (nil, groups.count, nil)
        }
        guard let total, let top = known.first, top.costMicro >= 0, total >= top.costMicro else { return nil }
        var remaining = total - top.costMicro
        for row in known.dropFirst() {
            guard row.costMicro >= 0, row.costMicro <= remaining else { return nil }
            remaining -= row.costMicro
        }
        guard remaining == 0 else { return nil }
        let safeTop = ProviderTotal(id: providerIDs.contains(top.id) ? top.id : "other", costMicro: top.costMicro)
        return (safeTop, groups.count - 1, groups.count > 1 ? total - top.costMicro : nil)
    }

    func isValid(at now: Date) -> Bool {
        guard dailyMicro.count == 14, dailyMicro.allSatisfy({ $0.map { $0 >= 0 } ?? true }),
              spendingAsOf.timeIntervalSince(now) <= 300, pendingAsOf.timeIntervalSince(now) <= 300,
              unmetered >= 0, uncertain >= 0, pendingCount >= 0, otherCount >= 0,
              ["system", "en", "ja", "zh-Hant"].contains(language) else { return false }
        guard let totalMicro else { return topProvider == nil && otherMicro == nil }
        guard let topProvider, Self.providerIDs.contains(topProvider.id),
              topProvider.costMicro >= 0, totalMicro >= topProvider.costMicro,
              (otherMicro ?? 0) == totalMicro - topProvider.costMicro else { return false }
        return otherCount > 0 ? otherMicro != nil : otherMicro == nil
    }

    static func isStale(_ asOf: Date, at now: Date) -> Bool {
        now.timeIntervalSince(asOf) >= 86_400
    }
}

struct WidgetRefreshState {
    struct Request {
        let revision: Int
        let context: Int
    }

    private var attempt: Date?
    private var revision = 0

    mutating func begin(at now: Date, context: Int) -> Request? {
        if let attempt, now.timeIntervalSince(attempt) < 60 { return nil }
        self.attempt = now
        revision += 1
        return Request(revision: revision, context: context)
    }

    func isCurrent(_ request: Request, context: Int) -> Bool {
        request.revision == revision && request.context == context
    }

    mutating func invalidate() {
        revision += 1
        attempt = nil
    }
}

enum WidgetSnapshotCache {
    static let group = "group.app.sorevan.masterkey"
    static let fileName = "widget-snapshot-v1.json"
    static let maximumBytes = 8_192
    static var file: URL? {
        #if os(iOS)
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?.appendingPathComponent(fileName)
        #else
        nil
        #endif
    }

    static func read(from file: URL?, at now: Date = .now) -> WidgetSnapshot? {
        guard let file, let handle = try? FileHandle(forReadingFrom: file) else { return nil }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: maximumBytes + 1), data.count <= maximumBytes,
              let snapshot = try? JSONDecoder().decode(WidgetSnapshot.self, from: data), snapshot.isValid(at: now) else { return nil }
        return snapshot
    }

    static func write(_ snapshot: WidgetSnapshot, to file: URL?, at now: Date = .now) throws {
        guard let file, snapshot.isValid(at: now) else { throw CocoaError(.fileWriteUnknown) }
        let data = try JSONEncoder().encode(snapshot)
        guard data.count <= maximumBytes else { throw CocoaError(.fileWriteUnknown) }
        #if os(iOS)
        try data.write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        #else
        try data.write(to: file, options: .atomic)
        #endif
    }

    static func clear(_ file: URL?) {
        if let file { try? FileManager.default.removeItem(at: file) }
    }
}

enum WidgetDestination: String {
    case keys, inbox

    var url: URL { URL(string: "keyala://widget/" + rawValue)! }
    init?(url: URL) {
        guard let destination = [Self.keys, .inbox].first(where: { $0.url.absoluteString == url.absoluteString }) else { return nil }
        self = destination
    }
}
