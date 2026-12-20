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

private enum WidgetPalette {
    static let forest = Color(red: 0.13, green: 0.34, blue: 0.23)
    static let mint = Color(red: 0.68, green: 0.88, blue: 0.74)
}

struct SpendingWidgetCard: View {
    let entry: KeyalaWidgetEntry
    @Environment(\.showsWidgetContainerBackground) private var showsBackground
    @Environment(\.widgetRenderingMode) private var renderingMode
    private var fullColor: Bool { showsBackground && renderingMode == .fullColor }
    private var ink: Color { fullColor ? .white : .primary }
    private var accent: Color { fullColor ? WidgetPalette.mint : .primary }

    private var stale: Bool {
        entry.snapshot.map { WidgetSnapshot.isStale($0.spendingAsOf, at: entry.date) } ?? false
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label(entry.text("Known costs, 30 days"), systemImage: "chart.line.uptrend.xyaxis")
                .font(.subheadline.weight(.semibold)).accessibilityAddTraits(.isHeader)
            if let snapshot = entry.snapshot {
                HStack(spacing: 12) {
                    Text(entry.amount(snapshot.totalMicro))
                        .font(.largeTitle.bold()).monospacedDigit().lineLimit(1).minimumScaleFactor(0.55)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .accessibilityHint(breakdown(snapshot))
                    if entry.amount(snapshot.totalMicro).count <= 11, snapshot.dailyMicro.contains(where: { $0 != nil }) {
                        VStack(spacing: 4) {
                            trend(snapshot.dailyMicro)
                            Text(entry.text("14-day trend")).font(.subheadline).foregroundStyle(accent)
                                .accessibilityHidden(true)
                        }.frame(width: 104)
                    }
                }.opacity(stale ? 0.72 : 1)
                Spacer(minLength: 0)
                HStack {
                    if stale {
                        Label(entry.text("Refresh"), systemImage: "clock.badge.exclamationmark")
                            .accessibilityLabel(entry.text("Open Keyala to update"))
                    } else if entry.isSample {
                        Text(entry.text("Sample data"))
                    } else {
                        Label(snapshot.spendingAsOf.formatted(date: .omitted, time: .shortened), systemImage: "clock")
                            .accessibilityLabel(entry.updated(snapshot.spendingAsOf))
                    }
                    Spacer(minLength: 4)
                    if snapshot.unmetered > 0 || snapshot.uncertain > 0 {
                        Text(entry.text("Partial data")).fontWeight(.semibold)
                            .accessibilityLabel(entry.text("Some requests have unknown costs"))
                    }
                }.font(.subheadline).foregroundStyle(accent)
            } else {
                Spacer(minLength: 0)
                Text(entry.text("Usage unavailable")).font(.title3.bold())
                Text(entry.text("Open Keyala to update")).font(.subheadline)
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        .environment(\.locale, entry.locale)
        .foregroundStyle(ink).lineLimit(1).minimumScaleFactor(0.75)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .privacySensitive(entry.snapshot != nil)
        .widgetURL(WidgetDestination.keys.url)
    }

    private func breakdown(_ snapshot: WidgetSnapshot) -> String {
        guard let top = snapshot.topProvider else { return "" }
        let names = ["openai": "OpenAI", "anthropic": "Anthropic", "openrouter": "OpenRouter"]
        let first = (names[top.id] ?? entry.text("Other provider")) + " " + entry.amount(top.costMicro)
        guard snapshot.otherCount > 0 else { return first }
        let other = String(format: entry.text("Other (%@)"), locale: entry.locale, snapshot.otherCount.formatted())
        return first + ", " + other + " " + entry.amount(snapshot.otherMicro)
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
        return Chart(points) { point in
            LineMark(x: .value("Day", point.id), y: .value("Known cost", point.value), series: .value("Run", point.run)).lineStyle(StrokeStyle(lineWidth: 2.5, lineCap: .round, lineJoin: .round))
                .foregroundStyle(accent)
            PointMark(x: .value("Day", point.id), y: .value("Known cost", point.value)).symbolSize(10)
                .foregroundStyle(accent)
        }
        .chartXScale(domain: 0...13).chartXAxis(.hidden).chartYAxis(.hidden)
        .frame(height: 34)
        .accessibilityLabel(entry.text("14-day trend"))
        .accessibilityValue(values.map(entry.amount).joined(separator: ", "))
    }
}

struct InboxWidgetCard: View {
    let entry: KeyalaWidgetEntry
    @Environment(\.colorScheme) private var scheme
    private var accent: Color { scheme == .dark ? WidgetPalette.mint : WidgetPalette.forest }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Label(entry.text("Inbox"), systemImage: "tray.fill")
                .font(.headline).foregroundStyle(accent).widgetAccentable()
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            if let snapshot = entry.snapshot {
                let stale = WidgetSnapshot.isStale(snapshot.pendingAsOf, at: entry.date)
                let count = snapshot.pendingCount.formatted(.number.locale(entry.locale))
                Text(count).font(.system(size: 48, weight: .bold, design: .rounded))
                    .monospacedDigit().minimumScaleFactor(0.5)
                    .foregroundStyle(stale ? Color.secondary : Color.primary)
                    .accessibilityLabel(entry.text("Pending approvals"))
                    .accessibilityValue(count + ", " + entry.updated(snapshot.pendingAsOf))
                    .privacySensitive()
                if stale {
                    Label(entry.text("Refresh"), systemImage: "clock.badge.exclamationmark")
                        .accessibilityLabel(entry.text("Open Keyala to update"))
                } else {
                    Text(entry.text(entry.isSample ? "Sample data" : "Waiting"))
                        .accessibilityHidden(true)
                }
            } else {
                Text("—").font(.largeTitle.bold()).accessibilityLabel(entry.text("Count unavailable"))
                Text(entry.text("Open Keyala to update")).lineLimit(2)
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        .font(.subheadline.weight(.medium)).lineLimit(1).minimumScaleFactor(0.72)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .widgetURL(WidgetDestination.inbox.url)
    }
}

struct KeyalaSpendingWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "KeyalaSpending", provider: KeyalaWidgetProvider()) { entry in
            SpendingWidgetCard(entry: entry).containerBackground(WidgetPalette.forest, for: .widget)
        }
        .configurationDisplayName("Keyala spending")
        .description("See your recorded 30-day usage and 14-day trend.")
        .supportedFamilies([.systemMedium])
    }
}

struct KeyalaInboxWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "KeyalaInbox", provider: KeyalaWidgetProvider()) { entry in
            InboxWidgetCard(entry: entry).containerBackground(for: .widget) {
                Color(uiColor: UIColor { traits in
                    traits.userInterfaceStyle == .dark
                        ? UIColor(red: 0.14, green: 0.135, blue: 0.12, alpha: 1)
                        : UIColor(red: 0.98, green: 0.97, blue: 0.95, alpha: 1)
                })
            }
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
