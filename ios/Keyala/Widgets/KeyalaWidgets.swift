import Charts
import SwiftUI
import WidgetKit

struct KeyalaWidgetEntry: TimelineEntry {
    let date: Date
    let snapshot: WidgetSnapshot?
    var isSample = false

    var language: String { snapshot?.language ?? "system" }
    var locale: Locale { language == "system" ? .current : Locale(identifier: language) }

    func text(_ key: String) -> String {
        guard language != "system", let path = Bundle.main.path(forResource: language, ofType: "lproj"),
              let bundle = Bundle(path: path) else {
            return Bundle.main.localizedString(forKey: key, value: key, table: nil)
        }
        return bundle.localizedString(forKey: key, value: key, table: nil)
    }

    func amount(_ micro: Int64?) -> String {
        guard let micro else { return text("Unknown") }
        return (Decimal(micro) / 1_000_000).formatted(.currency(code: "USD").precision(.fractionLength(2...6)).locale(locale))
    }

    func updated(_ date: Date) -> String {
        if isSample { return text("Sample data") }
        var format = Date.FormatStyle.dateTime.month(.abbreviated).day().hour().minute().locale(locale)
        format.timeZone = .gmt
        return String(format: text("Updated %@ UTC"), locale: locale, date.formatted(format))
    }
}

struct KeyalaWidgetProvider: TimelineProvider {
    func placeholder(in context: Context) -> KeyalaWidgetEntry {
        KeyalaWidgetEntry(date: .now, snapshot: nil)
    }
    func getSnapshot(in context: Context, completion: @escaping (KeyalaWidgetEntry) -> Void) {
        let now = Date.now
        if context.isPreview {
            completion(KeyalaWidgetEntry(date: now, snapshot: Self.sample(at: now), isSample: true))
        } else {
            completion(KeyalaWidgetEntry(date: now, snapshot: WidgetSnapshotCache.read(from: WidgetSnapshotCache.file, at: now)))
        }
    }
    func getTimeline(in context: Context, completion: @escaping (Timeline<KeyalaWidgetEntry>) -> Void) {
        let now = Date.now
        let snapshot = WidgetSnapshotCache.read(from: WidgetSnapshotCache.file, at: now)
        let dates = snapshot.map { snapshot in
            Set([snapshot.spendingAsOf, snapshot.pendingAsOf].map { $0.addingTimeInterval(86_400) })
                .filter { $0 > now }.sorted()
        } ?? []
        let entries = ([now] + dates).map { KeyalaWidgetEntry(date: $0, snapshot: snapshot) }
        completion(Timeline(entries: entries, policy: .never))
    }

    static func sample(at now: Date, language: String = "system") -> WidgetSnapshot {
        WidgetSnapshot(spendingAsOf: now, pendingAsOf: now, totalMicro: 12_450_000,
                       topProvider: .init(id: "openrouter", costMicro: 8_100_000),
                       otherCount: 2, otherMicro: 4_350_000,
                       dailyMicro: [95_000, 235_000, 155_000, 328_000, nil, 220_000, 380_000, 245_000, 410_000,
                                    385_000, 215_000, 360_000, 185_000, 475_000],
                       unmetered: 2, uncertain: 0, pendingCount: 3, language: language)
    }
}

struct SpendingWidgetCard: View {
    let entry: KeyalaWidgetEntry

    private var stale: Bool {
        entry.snapshot.map { WidgetSnapshot.isStale($0.spendingAsOf, at: entry.date) } ?? false
    }

    var body: some View {
        Group {
            if let snapshot = entry.snapshot {
                ViewThatFits(in: .vertical) {
                    detailed(snapshot)
                    VStack(alignment: .leading, spacing: 4) {
                        heading
                        amount(snapshot)
                        footer(snapshot)
                    }
                }.privacySensitive()
            } else {
                VStack(alignment: .leading, spacing: 8) {
                    heading
                    Text(entry.text("Usage unavailable")).font(.headline)
                    Text(entry.text("Open Keyala to update")).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .widgetURL(WidgetDestination.keys.url)
    }

    private var heading: some View {
        Text(entry.text("Known costs, 30 days")).font(.subheadline.weight(.semibold))
            .accessibilityAddTraits(.isHeader)
    }

    private func amount(_ snapshot: WidgetSnapshot) -> some View {
        Text(entry.amount(snapshot.totalMicro)).font(.title.bold()).monospacedDigit()
            .lineLimit(1).minimumScaleFactor(0.55)
            .foregroundStyle(stale ? Color.secondary : Color.primary)
    }

    private func detailed(_ snapshot: WidgetSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            heading
            HStack(alignment: .center, spacing: 14) {
                VStack(alignment: .leading, spacing: 3) {
                    amount(snapshot)
                    if let top = snapshot.topProvider {
                        let names = ["openai": "OpenAI", "anthropic": "Anthropic", "openrouter": "OpenRouter"]
                        breakdownRow(names[top.id] ?? entry.text("Other provider"), top.costMicro)
                    }
                    if snapshot.otherCount > 0 {
                        let count = snapshot.otherCount.formatted(.number.locale(entry.locale))
                        breakdownRow(String(format: entry.text("Other (%@)"), locale: entry.locale, count), snapshot.otherMicro)
                    }
                }.frame(maxWidth: .infinity, alignment: .leading)
                trend(snapshot.dailyMicro).frame(maxWidth: 105)
            }
            footer(snapshot)
        }
    }

    private func breakdownRow(_ label: String, _ cost: Int64?) -> some View {
        HStack(spacing: 4) {
            Text(label).fontWeight(.medium)
            Spacer(minLength: 3)
            Text(entry.amount(cost)).monospacedDigit()
        }
        .font(.caption2).lineLimit(1).minimumScaleFactor(0.75)
        .foregroundStyle(.secondary)
        .accessibilityElement(children: .combine)
    }

    private func footer(_ snapshot: WidgetSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(entry.text("Keyala records, UTC") + " / " + entry.updated(snapshot.spendingAsOf))
            if stale { Text(entry.text("Open Keyala to update")).fontWeight(.semibold) }
            if snapshot.unmetered > 0 || snapshot.uncertain > 0 {
                Text(entry.text("Some requests have unknown costs"))
            }
        }.font(.caption2).foregroundStyle(.secondary)
    }

    private struct TrendPoint: Identifiable {
        let id: Int
        let run: Int
        let value: Int64
    }

    private func trend(_ values: [Int64?]) -> some View {
        var run = 0
        let points = values.enumerated().compactMap { offset, value -> TrendPoint? in
            guard let value else { run += 1; return nil }
            return TrendPoint(id: offset, run: run, value: value)
        }
        return VStack(alignment: .leading, spacing: 2) {
            Text(entry.text("14-day trend")).font(.caption2).foregroundStyle(.secondary)
            if points.isEmpty {
                Text(entry.text("Unknown")).font(.caption2).foregroundStyle(.secondary)
            } else {
                Chart(points) { point in
                    LineMark(x: .value("Day", point.id), y: .value("Known cost", point.value), series: .value("Run", point.run))
                        .foregroundStyle(stale ? Color.secondary : Color.teal)
                    PointMark(x: .value("Day", point.id), y: .value("Known cost", point.value)).symbolSize(7)
                        .foregroundStyle(stale ? Color.secondary : Color.teal)
                }
                .chartXScale(domain: 0...13).chartXAxis(.hidden).chartYAxis(.hidden)
                .frame(height: 30)
                .accessibilityLabel(entry.text("14-day trend"))
                .accessibilityValue(values.map(entry.amount).joined(separator: ", "))
            }
        }
    }
}

struct InboxWidgetCard: View {
    let entry: KeyalaWidgetEntry

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Label(entry.text("Inbox"), systemImage: "tray").font(.subheadline.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            if let snapshot = entry.snapshot {
                let stale = WidgetSnapshot.isStale(snapshot.pendingAsOf, at: entry.date)
                Text(snapshot.pendingCount.formatted(.number.locale(entry.locale)))
                    .font(.largeTitle.bold()).monospacedDigit().lineLimit(1).minimumScaleFactor(0.5)
                    .foregroundStyle(stale ? Color.secondary : Color.primary)
                    .accessibilityLabel(entry.text("Pending approvals"))
                    .accessibilityValue(snapshot.pendingCount.formatted(.number.locale(entry.locale)))
                    .privacySensitive()
                Text(entry.text("Pending approvals")).font(.caption).accessibilityHidden(true)
                Text(entry.updated(snapshot.pendingAsOf)).font(.caption2).foregroundStyle(.secondary)
                if stale {
                    Text(entry.text("Open Keyala to update")).font(.caption2).foregroundStyle(.secondary)
                }
            } else {
                Text(entry.text("Count unavailable")).font(.headline)
                Text(entry.text("Open Keyala to update")).font(.caption2).foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .widgetURL(WidgetDestination.inbox.url)
    }
}

struct KeyalaSpendingWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "KeyalaSpending", provider: KeyalaWidgetProvider()) { entry in
            SpendingWidgetCard(entry: entry).containerBackground(.background, for: .widget)
        }
        .configurationDisplayName("Keyala spending")
        .description("See your recorded 30-day usage and 14-day trend.")
        .supportedFamilies([.systemMedium])
    }
}

struct KeyalaInboxWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "KeyalaInbox", provider: KeyalaWidgetProvider()) { entry in
            InboxWidgetCard(entry: entry).containerBackground(.background, for: .widget)
        }
        .configurationDisplayName("Keyala Inbox")
        .description("See how many approvals are waiting.")
        .supportedFamilies([.systemSmall])
    }
}

@main
struct KeyalaWidgetBundle: WidgetBundle {
    var body: some Widget {
        KeyalaSpendingWidget()
        KeyalaInboxWidget()
    }
}
