import Foundation

@main enum WidgetSnapshotChecks {
    static func main() throws {
        let now = Date(timeIntervalSince1970: 2_000_000_000)
        let totals = WidgetSnapshot.breakdown(total: 20, groups: [("openai", 11), ("anthropic", 9), ("openrouter", nil)])
        precondition(totals?.top == .init(id: "openai", costMicro: 11))
        precondition(totals?.otherCount == 2 && totals?.otherMicro == 9)
        precondition(WidgetSnapshot.breakdown(total: 19, groups: [("openai", 11), ("anthropic", 9)]) == nil)
        precondition(WidgetSnapshot.breakdown(total: nil, groups: [("openai", nil)])?.top == nil)
        precondition(WidgetSnapshot.breakdown(total: 0, groups: [("openai", 0)])?.top?.costMicro == 0)
        let mixed = WidgetSnapshot.breakdown(total: 11, groups: [("openai", 11), ("anthropic", nil)])
        precondition(mixed?.otherCount == 1 && mixed?.otherMicro == 0)
        precondition(WidgetSnapshot.breakdown(total: 1, groups: [("user-controlled", 1)])?.top?.id == "other")
        precondition(!WidgetSnapshot.isStale(now, at: now.addingTimeInterval(86_399)))
        precondition(WidgetSnapshot.isStale(now, at: now.addingTimeInterval(86_400)))

        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { WidgetSnapshotCache.clear(file) }
        let snapshot = WidgetSnapshot(
            spendingAsOf: now, pendingAsOf: now, totalMicro: nil, topProvider: nil, otherCount: 0, otherMicro: nil,
            dailyMicro: [0] + Array(repeating: nil, count: 13),
            unmetered: 1, uncertain: 1, pendingCount: 0, language: "zh-Hant"
        )
        try WidgetSnapshotCache.write(snapshot, to: file, at: now)
        let loaded = WidgetSnapshotCache.read(from: file, at: now)
        precondition(loaded == snapshot && loaded?.totalMicro == nil && loaded?.dailyMicro[0] == 0)
        precondition(loaded?.dailyMicro[1] == nil)
        precondition(WidgetSnapshotCache.read(from: file, at: now.addingTimeInterval(-301)) == nil)
        try Data(repeating: 0, count: WidgetSnapshotCache.maximumBytes + 1).write(to: file)
        precondition(WidgetSnapshotCache.read(from: file, at: now) == nil)
        try WidgetSnapshotCache.write(snapshot, to: file, at: now)
        WidgetSnapshotCache.clear(file)
        precondition(WidgetSnapshotCache.read(from: file, at: now) == nil)

        var refresh = WidgetRefreshState()
        let old = refresh.begin(at: now, context: 1)!
        precondition(refresh.begin(at: now.addingTimeInterval(59), context: 1) == nil)
        precondition(!refresh.isCurrent(old, context: 2))
        refresh.invalidate()
        let fresh = refresh.begin(at: now.addingTimeInterval(5), context: 2)!
        precondition(!refresh.isCurrent(old, context: 2) && refresh.isCurrent(fresh, context: 2))
        let later = refresh.begin(at: now.addingTimeInterval(65), context: 2)!
        precondition(!refresh.isCurrent(fresh, context: 2) && refresh.isCurrent(later, context: 2))

        for destination in [WidgetDestination.keys, .inbox] {
            precondition(WidgetDestination(url: destination.url) == destination)
        }
        for bad in ["keyala://widget/keys?approve=1", "keyala://widget/approve", "keyala://widget/%6beys", "https://widget/keys"] {
            precondition(WidgetDestination(url: URL(string: bad)!) == nil)
        }
        print("KEYALA-31 widget cache checks passed")
    }
}
