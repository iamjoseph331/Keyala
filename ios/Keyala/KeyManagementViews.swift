import UniformTypeIdentifiers
import Charts
import PDFKit
import SwiftUI

extension KeyRecord {
    var selectionTitle: String {
        [project, label, "••••\(lastFour)"].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " / ")
    }
}

struct VaultView: View {
    var returnConnectCode: String? = nil
    var suggestedProvider: Provider? = nil
    @EnvironmentObject private var store: AppStore
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @AppStorage(UsageDisplayMode.storageKey) private var usageMode: UsageDisplayMode = .money
    @AppStorage("providerWatchlist.v1") private var savedWatchlist = Data()
    @State private var showAdd = false
    @State private var showUsage = false
    @State private var selectedProvider: Provider?
    @Environment(\.colorScheme) private var colorScheme
    @State private var addingProvider: Provider?
    @State private var computerSetupContext: Int?
    @State private var showProviders = false
    @State private var removal: ProviderRemoval?
    @State private var showStatements = false
    @State private var showUsageExplanation = false
    @State private var editing = false
    @State private var wiggle = false
    @State private var walletUsage: UsageReport?
    @State private var walletLoading = false

    private var watchlist: ProviderWatchlist {
        (try? JSONDecoder().decode(ProviderWatchlist.self, from: savedWatchlist)) ?? ProviderWatchlist()
    }
    private var keyVendors: [String] { store.keys.filter { $0.status == "active" }.map { $0.provider.rawValue } }
    private var providers: [Provider] { watchlist.visible(keyVendors: keyVendors).map(Provider.init(rawValue:)) }
    private var addable: [Provider] {
        ProviderDefinition.keyProviders(store.providers, excluding: providers)
    }

    var body: some View {
        List {
            Section {
                R6PageTitle(title: "Keys")
                UsageModePicker()
                InfoBanner(areas: [.keys, .developer])
            }.listRowBackground(Color.clear).listRowSeparator(.hidden)
            Section {
                HStack(spacing: 10) {
                    Button { showUsage = true } label: {
                        VStack(alignment: .leading, spacing: 7) {
                            Text(usageText(walletUsage?.totals, mode: usageMode, emptyMoneyAsZero: true))
                                .font(.largeTitle.bold()).monospacedDigit()
                                .lineLimit(1).minimumScaleFactor(0.5)
                            Text(periodCaption).font(.body.weight(.medium))
                            if usageMode.isPartial(walletUsage?.totals) {
                                Text("Partial data").font(.subheadline.weight(.semibold))
                            }
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                    }.buttonStyle(.borderless).foregroundStyle(.white)
                    if usageMode.isPartial(walletUsage?.totals) {
                        Button { showUsageExplanation = true } label: {
                            Image(systemName: "info.circle").frame(width: 44, height: 44)
                        }.foregroundStyle(.white).accessibilityLabel(Text(LocalizedStringKey(usageMode == .money ? "About partial costs" : "Reported usage only")))
                    }
                    if walletLoading { ProgressView().tint(.white).accessibilityLabel("Loading usage") }
                    Button { showUsage = true } label: {
                        Image(systemName: "chevron.right").font(.subheadline).frame(width: 44, height: 44)
                    }.buttonStyle(.borderless).foregroundStyle(.white.opacity(0.75))
                        .accessibilityLabel("View usage")
                }.buttonStyle(.borderless)
            }.listRowBackground(Color(red: 0.13, green: 0.34, blue: 0.23))
            if store.routingPreferencesLoaded && store.routingPreferences.openRouterForDirectAPIs {
                Section {
                    Button {
                        NotificationCenter.default.post(name: .keyalaOpenSettings, object: nil)
                    } label: {
                        HStack(spacing: 5) {
                            Spacer()
                            Text("New apps:").font(.caption.weight(.semibold))
                            ProviderMark(provider: .openRouter, size: 18)
                        }.frame(minHeight: 44)
                    }.foregroundStyle(colorScheme == .dark ? Color(red: 0.95, green: 0.64, blue: 0.61) : Color(red: 0.62, green: 0.20, blue: 0.18))
                        .accessibilityLabel("New apps use OpenRouter. Open Settings.")
                }.listRowBackground(Color.clear).listRowSeparator(.hidden)
                    .listRowInsets(EdgeInsets(top: 0, leading: 0, bottom: 0, trailing: 0))
            }
            Section {
                ForEach(providers) { provider in providerRow(provider) }
                    .onMove { source, destination in
                        var order = providers.map(\.rawValue)
                        order.move(fromOffsets: source, toOffset: destination)
                        var value = watchlist
                        value.order = order + value.order.filter { !order.contains($0) }
                        save(value)
                    }
                Button { showProviders = true } label: {
                    Label("Add provider", systemImage: "plus").frame(maxWidth: .infinity, minHeight: 44)
                }.listRowBackground(KeyalaStyle.muted.opacity(0.15))
                    .buttonStyle(.borderless)
            }
            .listRowSeparator(.hidden)
            .listRowBackground(KeyalaStyle.panel)
        }
        .listStyle(.insetGrouped).listSectionSpacing(8).scrollContentBackground(.hidden).background(KeyalaStyle.navy)
        .navigationBarTitleDisplayMode(.inline)
        .environment(\.editMode, .constant(.active))
        .toolbar {
            if editing { ToolbarItem(placement: .topBarTrailing) { Button("Done") { editing = false; wiggle = false } } }
        }
        .modifier(R6PageSwipe(tab: 2, enabled: !editing))
        .modifier(R6FloatingMenu(actions: editing ? [] : [
            R6Action(id: "statements", title: "Usage statements", systemImage: "receipt") { showStatements = true },
            R6Action(id: "key", title: "Add a key", systemImage: "key.horizontal") { showAdd = true }
        ]))
        .navigationDestination(isPresented: $showUsage) { KeyUsageView() }
        .navigationDestination(item: $selectedProvider) { ProviderKeysView(provider: $0) }
        .sheet(isPresented: $showAdd, onDismiss: openComputerAfterDismissal) {
            R6KeySetupView(initialProvider: suggestedProvider ?? .openAI) { computerSetupContext = store.contextGeneration }
        }
        .sheet(item: $addingProvider, onDismiss: openComputerAfterDismissal) { provider in
            R6KeySetupView(initialProvider: provider) { computerSetupContext = store.contextGeneration }
        }
        .sheet(isPresented: $showStatements) { NavigationStack { StatementHistoryView().toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { showStatements = false } } } } }
        .sheet(item: $removal) { selection in
            ProviderRemovalView(selection: selection) {
                guard selection.generation == store.contextGeneration else { return }
                var value = watchlist
                value.hide(selection.provider.rawValue, keyVendors: keyVendors)
                save(value)
                store.showSuccess("Provider removed.")
            }
        }
        .sheet(isPresented: $showProviders) {
            NavigationStack {
                List {
                    ForEach(addable) { provider in
                        Button {
                            var value = watchlist; value.add(provider.rawValue); save(value)
                            showProviders = false
                        } label: {
                            HStack(spacing: 12) {
                                ProviderMark(provider: provider)
                                VStack(alignment: .leading) {
                                    Text(provider.title)
                                    SpeechAvailability(provider: provider)
                                }
                                Spacer()
                            }.frame(minHeight: 44).contentShape(Rectangle())
                                .accessibilityElement(children: .combine)
                        }.buttonStyle(.plain)
                    }
                    if addable.isEmpty { Text("All providers are already in your list.") }
                }
                .localizedNavigationTitle("Add provider").navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { showProviders = false } } }
            }
        }
        .alert("Keyala usage", isPresented: $showUsageExplanation) {
            Button("OK", role: .cancel) {}
        } message: { Text(LocalizedStringKey(usageMode == .money ? "Only known costs calculated by Keyala are included. Some requests have unknown costs. This is not a provider bill." : "Only reported usage is included. Missing token counts are left blank.")) }
        .onChange(of: store.contextGeneration) { _, _ in
            computerSetupContext = nil
            removal = nil
            showProviders = false
            showAdd = false; addingProvider = nil; selectedProvider = nil; showUsage = false; showStatements = false; walletUsage = nil; editing = false
        }
        .task(id: store.pendingKeyProvider) {
            if let provider = store.pendingKeyProvider { addingProvider = provider; store.pendingKeyProvider = nil }
        }
        .task(id: store.contextGeneration) { await loadWallet(); await store.loadRoutingPreferences() }
        .refreshable { await store.refresh(); await loadWallet() }
    }

    private func providerRow(_ provider: Provider) -> some View {
        let keys = store.keys.filter { $0.provider == provider && $0.status == "active" }
        let definition = store.providers.first { $0.provider == provider }
        let canProxy = definition?.capabilities.contains("proxy") ?? Provider.allCases.contains(provider)
        let needsAttention = keys.contains { ["invalid", "unverified", "unreachable"].contains($0.check?.result ?? "") }
            || store.grants.contains { grant in
                (grant.billingVendor ?? grant.provider) == provider && grant.needsKey(in: store.keys)
            }
        let amount: UsageStats? = {
            guard canProxy, let report = walletUsage else { return nil }
            if let group = report.groups.first(where: { $0.id == provider.rawValue || $0.vendor == provider.rawValue }) { return group.totals }
            return UsageStats()
        }()
        return HStack(spacing: 10) {
            if editing {
                Button {
                    beginRemoval(provider)
                } label: { Image(systemName: "minus.circle.fill").foregroundStyle(.red).frame(width: 44, height: 44) }
                    .accessibilityLabel(Text("Remove \(provider.title)"))
            }
            if keys.isEmpty {
                Button {
                    if !editing { addingProvider = provider }
                } label: {
                    providerLabel(provider, name: definition?.displayName ?? provider.title, count: keys.count, amount: amount, attention: needsAttention)
                }.buttonStyle(.plain)
            } else {
                Button { if !editing { selectedProvider = provider } } label: {
                    providerLabel(provider, name: definition?.displayName ?? provider.title, count: keys.count, amount: amount, attention: needsAttention)
                }.buttonStyle(.plain)
            }
            if !editing {
                Menu {
                    Button("Remove provider", systemImage: "trash", role: .destructive) { beginRemoval(provider) }
                } label: {
                    Image(systemName: "ellipsis").frame(width: 44, height: 44)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(Text("Actions for \(provider.title)"))
            }
        }
        .rotationEffect(.degrees(editing && !reduceMotion ? (wiggle ? 0.55 : -0.55) : 0))
        .animation(editing && !reduceMotion ? .easeInOut(duration: 0.15).repeatForever(autoreverses: true) : nil, value: wiggle)
        .onChange(of: editing) { _, value in wiggle = value && !reduceMotion }
        .simultaneousGesture(LongPressGesture(minimumDuration: 0.5).onEnded { _ in editing = true })
        .accessibilityAction(named: Text("Edit providers")) { editing = true }
        .accessibilityAction(named: Text("Move up")) { move(provider, by: -1) }
        .accessibilityAction(named: Text("Move down")) { move(provider, by: 1) }
        .accessibilityActions {
            Button("Remove provider", role: .destructive) { beginRemoval(provider) }
        }
    }

    private func beginRemoval(_ provider: Provider) {
        removal = ProviderRemoval(provider: provider,
                                  keys: store.keys.filter { $0.provider == provider && $0.status == "active" },
                                  generation: store.contextGeneration)
    }

    private func providerLabel(_ provider: Provider, name: String, count: Int, amount: UsageStats?, attention: Bool) -> some View {
        let layout = dynamicTypeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
            : AnyLayout(HStackLayout(spacing: 12))
        return layout {
            HStack(spacing: 12) {
                ProviderMark(provider: provider, size: 34)
                    .overlay(alignment: .topTrailing) {
                        if attention { Image(systemName: "exclamationmark.circle.fill").foregroundStyle(KeyalaStyle.warning).font(.caption) }
                    }
                VStack(alignment: .leading, spacing: 3) {
                    Text(name).font(.headline).foregroundStyle(KeyalaStyle.cream)
                    SpeechAvailability(provider: provider)
                    if count > 1 {
                        Text("\(count) keys").font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                    }
                }
            }
            if !dynamicTypeSize.isAccessibilitySize { Spacer(minLength: 4) }
            if count == 0 && (amount?.requests ?? 0) == 0 {
                Image(systemName: "plus").foregroundStyle(KeyalaStyle.teal).accessibilityLabel("Add a key")
            } else {
                Text(usageText(amount, mode: usageMode, emptyMoneyAsZero: true)).font(.body.weight(.semibold)).monospacedDigit()
                    .foregroundStyle(KeyalaStyle.cream).fixedSize(horizontal: false, vertical: true)
                    .accessibilityHint(count == 1 ? Text("1 key") : Text(""))
            }
        }.frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .contentShape(Rectangle())
            .accessibilityElement(children: .combine)
            .accessibilityValue(attention ? Text("Needs attention") : Text(""))
    }

    private var periodCaption: String {
        let dates = walletUsage?.period ?? UsagePeriod.days(30)
        guard let end = utcDate(dates.to), let last = usageCalendar.date(byAdding: .day, value: -1, to: end) else { return "—" }
        return String(dates.from.suffix(5)).replacingOccurrences(of: "-", with: "/") + " – " + String(utcDay(last).suffix(5)).replacingOccurrences(of: "-", with: "/") + " UTC"
    }
    private func openComputerAfterDismissal() {
        let context = computerSetupContext
        computerSetupContext = nil
        guard context == store.contextGeneration else { return }
        NotificationCenter.default.post(name: .keyalaAddFromComputer, object: returnConnectCode)
    }

    private func move(_ provider: Provider, by delta: Int) {
        var value = watchlist; value.move(provider.rawValue, by: delta, keyVendors: keyVendors); save(value)
    }
    private func save(_ value: ProviderWatchlist) { if let data = try? JSONEncoder().encode(value) { savedWatchlist = data } }
    private func loadWallet() async {
        walletUsage = nil
        guard store.account != nil, !store.demoMode else { return }
        let generation = store.contextGeneration
        walletLoading = true
        defer { if generation == store.contextGeneration { walletLoading = false } }
        do {
            let dates = UsageRange.month.dates
            let report = try await store.usage(from: dates.from, to: dates.to, provider: nil, groupBy: "vendor")
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            walletUsage = report
        } catch {
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            walletUsage = nil
        }
    }
}

private struct ProviderRemovalView: View {
    let selection: ProviderRemoval
    let onRemoved: () -> Void
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var confirmation = ""
    @State private var removing = false
    @State private var failure: String?
    @State private var removalTask: Task<Void, Never>?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text("Remove \(selection.provider.title)?").font(.headline)
                    if selection.keys.isEmpty {
                        Text("This removes the provider from your Keys list. You can add it again later.")
                    } else {
                        Text("This removes \(selection.keys.count) stored keys from Keyala. Apps using these keys will need a new key. Calls already sending may finish.")
                            .foregroundStyle(KeyalaStyle.warning)
                        Text("Your provider account is unchanged. Usage history and statements are kept.")
                    }
                }
                if !selection.keys.isEmpty {
                    Section("Keys to remove") {
                        ForEach(selection.keys) { key in Text(key.selectionTitle) }
                    }
                }
                Section {
                    Text("Type \(selection.provider.title) to confirm.")
                    TextField("Provider name", text: $confirmation)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                        .disabled(removing)
                        .accessibilityIdentifier("provider-removal-name")
                    if let failure { Text(failure).foregroundStyle(KeyalaStyle.warning) }
                    Button(role: .destructive, action: remove) {
                        HStack {
                            Text("Remove provider")
                            if removing { ProgressView() }
                        }.frame(minHeight: 44)
                    }.disabled(!selection.confirms(confirmation) || removing)
                }
            }
            .localizedNavigationTitle("Remove provider").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }.disabled(removing)
                }
            }
            .interactiveDismissDisabled(removing)
            .onChange(of: store.contextGeneration) { _, _ in dismiss() }
            .onDisappear { removalTask?.cancel() }
        }
    }

    private func remove() {
        guard selection.confirms(confirmation), !removing else { return }
        removing = true; failure = nil
        removalTask = Task { @MainActor in
            do {
                try await store.removeProviderKeys(selection)
                guard !Task.isCancelled, selection.generation == store.contextGeneration else { return }
                onRemoved()
                dismiss()
            } catch {
                guard !Task.isCancelled, selection.generation == store.contextGeneration else { return }
                confirmation = ""
                failure = localized("Removal stopped. Some keys may already have been removed. Close this screen to review the remaining keys.") + "\n" + error.localizedDescription
            }
            removing = false
        }
    }
}

private struct SpeechAvailability: View {
    let provider: Provider
    var body: some View {
        if provider.rawValue == "elevenlabs" {
            Text("Text-to-speech isn't supported yet. Coming later.")
                .font(.caption).foregroundStyle(KeyalaStyle.muted)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct R6KeySetupView: View {
    let initialProvider: Provider
    let onComputer: () -> Void
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var selected: Provider?
    @State private var paste = false
    private var provider: Provider { selected ?? initialProvider }
    private var availableProviders: [Provider] {
        ProviderDefinition.keyProviders(store.providers)
    }
    private var methods: [KeySetupMethod] {
        let caps = store.providers.first { $0.provider == provider }?.capabilities
            ?? (store.providers.isEmpty && Provider.allCases.contains(provider) ? ["proxy", "key_check"] + (provider == .openRouter ? ["oauth"] : []) : [])
        return KeySetupMethod.available(provider: provider, capabilities: caps)
    }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    InfoBanner(areas: [.keys])
                ScrollView(.horizontal) {
                    HStack(spacing: 20) {
                        ForEach(availableProviders) { item in
                            Button { selected = item } label: {
                                VStack(spacing: 8) {
                                    ProviderMark(provider: item, size: 42)
                                    Text(item.title).font(.caption)
                                }.padding(8)
                                    .overlay(RoundedRectangle(cornerRadius: 14).stroke(provider == item ? KeyalaStyle.teal : .clear, lineWidth: 2))
                            }.accessibilityAddTraits(provider == item ? .isSelected : [])
                        }
                    }
                }
                SpeechAvailability(provider: provider)
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 100))], spacing: 12) {
                    ForEach(methods, id: \.rawValue) { method in
                        Button { perform(method) } label: {
                            VStack(spacing: 12) {
                                Image(systemName: icon(method)).font(.title2)
                                Text(LocalizedStringKey(title(method))).font(.subheadline.weight(.semibold))
                            }.frame(maxWidth: .infinity, minHeight: 98)
                                .background(KeyalaStyle.muted.opacity(0.12), in: RoundedRectangle(cornerRadius: 18))
                        }.disabled(store.demoMode || store.isConnectingOpenRouter)
                    }
                }
                }
            }.padding(20).background(KeyalaStyle.navy)
                .localizedNavigationTitle("Add a key").navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } } }
                .sheet(isPresented: $paste) { KeyEditorView(provider: provider, fixedProvider: true, onSaved: { dismiss() }) }
                .onChange(of: store.contextGeneration) { _, _ in dismiss() }
        }.presentationDetents([.medium, .large]).presentationDragIndicator(.visible)
    }
    private func title(_ method: KeySetupMethod) -> String {
        switch method { case .paste: "Paste"; case .computer: "Computer"; case .signIn: "Sign in" }
    }
    private func icon(_ method: KeySetupMethod) -> String {
        switch method { case .paste: "doc.on.clipboard"; case .computer: "laptopcomputer"; case .signIn: "link" }
    }
    private func perform(_ method: KeySetupMethod) {
        switch method {
        case .paste: paste = true
        case .computer:
            onComputer()
            dismiss()
        case .signIn:
            let generation = store.contextGeneration
            let priorIDs = Set(store.keys.map(\.id))
            Task {
                await store.connectOpenRouter()
                if generation == store.contextGeneration && store.keys.contains(where: { !priorIDs.contains($0.id) }) { dismiss() }
            }
        }
    }
}

private struct ProviderKeysView: View {
    let provider: Provider
    @EnvironmentObject private var store: AppStore
    @State private var showAdd = false
    private var groups: [String: [KeyRecord]] {
        Dictionary(grouping: store.keys.filter { $0.provider == provider }) { $0.project ?? "" }
    }

    var body: some View {
        List {
            Section {
                SpeechAvailability(provider: provider)
                if store.providers.first(where: { $0.provider == provider })?.capabilities.contains("proxy") ?? Provider.allCases.contains(provider) {
                    NavigationLink {
                        KeyUsageView(provider: provider)
                    } label: { Label("Keyala usage", systemImage: "chart.xyaxis.line") }
                }
                Button { showAdd = true } label: { Label("Add a key", systemImage: "plus") }.disabled(store.demoMode)
            }
            ForEach(groups.keys.sorted(by: { $0.localizedStandardCompare($1) == .orderedAscending }), id: \.self) { project in
                Section {
                    ForEach(groups[project, default: []]) { key in
                        NavigationLink {
                            KeyDetailsView(keyID: key.id)
                        } label: {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(key.label)
                                Text("Key ending \(key.lastFour)").font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                            }
                        }
                    }
                } header: {
                    if project.isEmpty { Text("No project") } else { Text(project) }
                }
            }
        }
        .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
        .navigationTitle(provider.title).navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: $showAdd) { KeyEditorView(provider: provider, fixedProvider: true) }
    }
}

private struct KeyEditorView: View {
    enum Mode { case add, metadata(KeyRecord), rotate(KeyRecord) }
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var provider: Provider
    @State private var label: String
    @State private var project: String
    @State private var purpose: String
    @State private var secret = ""
    @State private var errorMessage: String?
    @State private var saving = false
    let mode: Mode
    let fixedProvider: Bool
    let onSaved: (() -> Void)?

    init(provider: Provider, fixedProvider: Bool = false, mode: Mode = .add, onSaved: (() -> Void)? = nil) {
        self.mode = mode
        self.fixedProvider = fixedProvider
        self.onSaved = onSaved
        _provider = State(initialValue: provider)
        if case .metadata(let key) = mode {
            _label = State(initialValue: key.label)
            _project = State(initialValue: key.project ?? "")
            _purpose = State(initialValue: key.purpose ?? "")
        } else {
            _label = State(initialValue: "")
            _project = State(initialValue: "")
            _purpose = State(initialValue: "")
        }
    }

    private var definition: ProviderDefinition? { store.providers.first { $0.provider == provider } }
    private var eligibleProviders: [Provider] {
        ProviderDefinition.keyProviders(store.providers)
    }

    private var title: String {
        switch mode {
        case .add: "Paste provider key"
        case .metadata: "Edit key details"
        case .rotate: "Replace key secret"
        }
    }
    private var requiresSecret: Bool { if case .metadata = mode { false } else { true } }
    private var showsMetadata: Bool { if case .rotate = mode { false } else { true } }

    var body: some View {
        NavigationStack {
            Form {
                if case .add = mode, !fixedProvider {
                    Picker("Provider", selection: $provider) {
                        ForEach(eligibleProviders) { Text($0.title).tag($0) }
                    }
                } else { LabeledContent("Provider", value: provider.title) }
                SpeechAvailability(provider: provider)
                if showsMetadata {
                    Section {
                        TextField("Key name", text: $label)
                        TextField("Project (optional)", text: $project)
                        TextField("Purpose (optional)", text: $purpose)
                    }
                }
                if requiresSecret {
                    Section {
                        if case .add = mode {
                            let url = definition.flatMap { URL(string: $0.consoleURL) } ?? provider.keysURL
                            if url.scheme == "https" { Link(destination: url) { Label("Create a key at \(provider.title)", systemImage: "arrow.up.right.square") } }
                        }
                        HStack {
                            SecureField(definition?.keyHint ?? provider.keyPlaceholder, text: $secret)
                                .textInputAutocapitalization(.never).autocorrectionDisabled().privacySensitive()
                            PasteButton(payloadType: String.self) { values in
                                if let value = values.first { secret = value.trimmingCharacters(in: .whitespacesAndNewlines) }
                            }.labelStyle(.iconOnly)
                        }
                        Text("Sent to your Keyala server over HTTPS and encrypted there. Saving does not make a billable model call.")
                            .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                        if case .rotate = mode {
                            Text("Apps bound to this key use the new secret for future requests. Revoke the old secret at the provider if needed.")
                                .font(.footnote).foregroundStyle(KeyalaStyle.warning)
                        }
                    }
                }
                if let errorMessage { Text(errorMessage).foregroundStyle(KeyalaStyle.warning) }
                if saving { ProgressView() }
            }
            .disabled(saving)
            .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
            .localizedNavigationTitle(title).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.disabled(saving) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save key") { save() }
                        .disabled(saving || store.demoMode || (requiresSecret && secret.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty))
                }
            }
            .interactiveDismissDisabled(saving)
            .onChange(of: provider) { _, _ in secret = "" }
            .onChange(of: store.contextGeneration) { _, _ in secret = ""; dismiss() }
            .onDisappear { secret = "" }
        }
    }

    private func save() {
        let value = secret.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !saving, !requiresSecret || !value.isEmpty else { return }
        let generation = store.contextGeneration
        saving = true
        errorMessage = nil
        Task {
            defer { saving = false }
            do {
                switch mode {
                case .add:
                    guard await store.addKey(provider: provider, value: value, label: label, purpose: purpose, project: project) else {
                        guard generation == store.contextGeneration else { return }
                        errorMessage = store.infoMessage ?? store.errorMessage
                        return
                    }
                case .metadata(let key):
                    try await store.updateKey(key, name: label, purpose: purpose, project: project)
                case .rotate(let key):
                    try await store.replaceKey(key, secret: value)
                }
                guard generation == store.contextGeneration else { return }
                secret = ""
                if let onSaved { onSaved() } else { dismiss() }
            } catch {
                guard generation == store.contextGeneration else { return }
                errorMessage = error.localizedDescription
            }
        }
    }
}

private struct KeyDetailsView: View {
    let keyID: String
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var selectedGrant: GrantRecord?
    @State private var edit = false
    @State private var rotate = false
    @State private var confirmRemoval = false
    @State private var busy = false
    @State private var errorMessage: String?

    var body: some View {
        Group {
            if let key = store.keys.first(where: { $0.id == keyID }) {
                Form {
                    Section {
                        LabeledContent("Provider", value: key.provider.title)
                        if store.providers.first(where: { $0.provider == key.provider })?.capabilities.contains("proxy") == false {
                            Text("This key can import provider usage. Apps cannot use it for requests through Keyala.")
                                .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                        }
                        LabeledContent("Key ending", value: key.lastFour)
                        if let project = key.project, !project.isEmpty { LabeledContent("Project", value: project) }
                        if let purpose = key.purpose, !purpose.isEmpty { LabeledContent("Purpose", value: purpose) }
                        if let created = key.createdAt { LabeledContent("Added", value: created.asDate) }
                        if let used = key.lastUsedViaKeyalaAt { LabeledContent("Last used in Keyala", value: used.asDate) }
                        Text("The full key cannot be viewed or exported.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    }
                    if store.providers.first(where: { $0.provider == key.provider })?.capabilities.contains("proxy") != false {
                        Section {
                            NavigationLink { KeyUsageView(provider: key.provider, keyID: key.id) } label: {
                                Label("Keyala usage", systemImage: "chart.xyaxis.line")
                            }
                        }
                    }
                    Section("Provider check") {
                        switch key.check?.result {
                        case "valid": Text("Verified at last check")
                        case "invalid": Text("Provider rejected this key")
                        case "unverified": Text("Provider could not verify this key’s permissions")
                        case "unreachable": Text("Provider could not be reached")
                        default: Text("No provider check recorded")
                        }
                        if let checkedAt = key.check?.checkedAt { LabeledContent("Last checked", value: checkedAt.asDate) }
                        Button("Check key") { perform { try await store.checkKey(key) } }
                            .disabled(busy || store.demoMode || store.providers.first { $0.provider == key.provider }?.capabilities.contains("key_check") == false)
                    }
                    Section("Connected apps") {
                        let apps = store.grants.filter { $0.keyID == key.id }
                        if apps.isEmpty { Text("No apps use this key.").foregroundStyle(KeyalaStyle.muted) }
                        ForEach(apps) { app in
                            Button { selectedGrant = app } label: { Label(app.appName, systemImage: "app") }
                        }
                    }
                    Section {
                        Button("Edit key details") { edit = true }
                        Button("Replace key secret") { rotate = true }
                        Button("Remove key", role: .destructive) { confirmRemoval = true }
                    }.disabled(busy || store.demoMode)
                    if let errorMessage { Text(errorMessage).foregroundStyle(KeyalaStyle.warning) }
                    if busy { ProgressView() }
                }
                .scrollContentBackground(.hidden)
                .navigationTitle(key.label)
                .sheet(item: $selectedGrant) { GrantDetailView(grant: $0) }
                .sheet(isPresented: $edit) { KeyEditorView(provider: key.provider, mode: .metadata(key)) }
                .sheet(isPresented: $rotate) { KeyEditorView(provider: key.provider, mode: .rotate(key)) }
                .confirmationDialog("Remove this key?", isPresented: $confirmRemoval, titleVisibility: .visible) {
                    Button("Remove key", role: .destructive) {
                        perform {
                            await store.removeKey(key)
                            if store.keys.contains(where: { $0.id == keyID }) { errorMessage = store.infoMessage ?? store.errorMessage }
                            else { dismiss() }
                        }
                    }
                } message: {
                    Text("Apps bound to this key need another key before they can make new requests. Revoke the secret at the provider separately.")
                }
            } else {
                ContentUnavailableView("Key unavailable", systemImage: "key.slash")
            }
        }
        .background(KeyalaStyle.navy)
        .onChange(of: store.contextGeneration) { _, _ in dismiss() }
    }

    private func perform(_ operation: @escaping () async throws -> Void) {
        guard !busy else { return }
        let generation = store.contextGeneration
        busy = true
        errorMessage = nil
        Task {
            defer { busy = false }
            do { try await operation() }
            catch {
                guard generation == store.contextGeneration else { return }
                errorMessage = error.localizedDescription
            }
        }
    }
}

private enum UsageRange: String, CaseIterable, Identifiable {
    case week, month, halfYear
    var id: Self { self }
    var title: LocalizedStringKey {
        switch self {
        case .week: "7 days"
        case .month: "30 days"
        case .halfYear: "6 months"
        }
    }

    var dates: (from: String, to: String) {
        let calendar = usageCalendar
        let today = calendar.startOfDay(for: .now)
        let end = calendar.date(byAdding: .day, value: 1, to: today) ?? today
        let start: Date
        switch self {
        case .week: start = calendar.date(byAdding: .day, value: -7, to: end) ?? today
        case .month: start = calendar.date(byAdding: .day, value: -30, to: end) ?? today
        case .halfYear: start = calendar.date(byAdding: .month, value: -6, to: end) ?? today
        }
        return (utcDay(start), utcDay(end))
    }
}

private var usageCalendar: Calendar {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = .gmt
    return calendar
}

private func utcDay(_ date: Date) -> String {
    UsagePeriod.dateString(date)
}

private func utcDate(_ day: String) -> Date? {
    ISO8601DateFormatter().date(from: "\(day)T00:00:00Z")
}

private func usageUSD(_ value: Int64) -> String {
    (Decimal(value) / 1_000_000).formatted(.currency(code: "USD").precision(.fractionLength(2...6)).locale(AppLanguage.selected.locale))
}

private struct UsageModePicker: View {
    @AppStorage(UsageDisplayMode.storageKey) private var mode: UsageDisplayMode = .money
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    var body: some View {
        if dynamicTypeSize.isAccessibilitySize { picker }
        else { picker.pickerStyle(.segmented) }
    }
    private var picker: some View {
        Picker("Usage display", selection: $mode) {
            ForEach(UsageDisplayMode.allCases, id: \.self) { value in
                Text(LocalizedStringKey(value.title)).tag(value)
            }
        }.frame(minHeight: 44).modifier(R6SwipeReservedArea())
    }
}

private func usageText(_ stats: UsageStats?, mode: UsageDisplayMode, emptyMoneyAsZero: Bool = false) -> String {
    let amount = mode.amount(stats) ?? (mode == .money && emptyMoneyAsZero ? R6UsageAmount(stats).micro : nil)
    guard let amount else { return "—" }
    if mode == .money { return usageUSD(amount) }
    return String(format: localized("%@ tokens"), amount.formatted())
}

private struct KeyUsageView: View {
    var provider: Provider? = nil
    var keyID: String? = nil
    @AppStorage(UsageDisplayMode.storageKey) private var usageMode: UsageDisplayMode = .money
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @State private var period = UsageRange.month
    @State private var showTable = false
    @State private var showCalculation = false
    @State private var showOther = false
    @State private var selectedDay: String?
    @State private var selectedDate: Date?
    @State private var report: UsageReport?
    @State private var errorMessage: String?
    @State private var reload = 0
    private var days: [String] { report?.series.map(\.date) ?? [] }
    private var dayIndex: Int? { days.firstIndex(of: selectedDay ?? "") }

    var body: some View {
        List {
            Section {
                UsageModePicker()
                if dynamicTypeSize.isAccessibilitySize { periodPicker }
                else { periodPicker.pickerStyle(.segmented) }
            }.listRowBackground(Color.clear).listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
            if let errorMessage {
                Section {
                    Text(errorMessage).foregroundStyle(KeyalaStyle.warning)
                    Button("Retry") { reload += 1 }
                }
            } else if let report {
                Section {
                    usageSummary(report)
                }.listRowBackground(Color(red: 0.13, green: 0.34, blue: 0.23))
                Section {
                    if !showTable {
                        if report.groups.contains(where: { usageMode.amount($0.totals) != nil }) { chart(report) }
                        else { Text("No reported values for this unit.").foregroundStyle(KeyalaStyle.muted) }
                    }
                    if provider != nil && keyID == nil && report.unattributed.requests > 0 {
                        LabeledContent("Requests without a key recorded", value: report.unattributed.requests.formatted())
                        LabeledContent("Usage without a key recorded", value: usageText(report.unattributed, mode: usageMode))
                    }
                }.listRowBackground(KeyalaStyle.panel)
                if let selectedDay {
                    Section {
                        dayControls
                        ForEach(Array(report.groups.prefix(5))) { group in
                            usageRow(group, on: selectedDay)
                        }
                        if report.groups.count > 5 {
                            DisclosureGroup("Other", isExpanded: $showOther) {
                                ForEach(Array(report.groups.dropFirst(5))) { group in
                                    usageRow(group, on: selectedDay)
                                }
                            }
                        }
                        if report.groups.isEmpty { Text("No Keyala requests in this period.") }
                    }.listRowBackground(KeyalaStyle.panel)
                }
            } else { ProgressView("Loading usage…") }
            let observations = store.usageConnections.filter { (provider == nil || $0.vendor == provider) && (keyID == nil || $0.keyID == keyID) }
            if !observations.isEmpty {
                Section {
                    DisclosureGroup("Provider usage observations") {
                        Text("Readings from providers are separate from Keyala’s calculated usage. Account readings can repeat across keys.")
                            .foregroundStyle(KeyalaStyle.muted)
                        ForEach(observations) { connection in
                            UsageObservation(connection: connection)
                        }
                    }
                }.listRowBackground(KeyalaStyle.panel)
            }
        }
        .listSectionSpacing(12)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button { showCalculation = true } label: { Image(systemName: "info.circle") }
                    .accessibilityLabel("Usage details")
            }
        }
        .alert("Usage details", isPresented: $showCalculation) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(LocalizedStringKey(usageMode == .money ? "Usage calculated by Keyala in UTC. Provider bills may differ. Missing costs are left blank." : "Only reported usage is included. Missing token counts are left blank."))
        }
        .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
        .localizedNavigationTitle("Keyala usage").navigationBarTitleDisplayMode(.inline)
        .task { try? await store.loadUsageConnections() }
        .task(id: "\(period):\(store.contextGeneration):\(reload)") { await load() }
        .onChange(of: store.contextGeneration) { _, _ in report = nil; dismiss() }
        .onChange(of: selectedDate) { _, date in
            guard let date, let closest = days.compactMap(utcDate).min(by: {
                abs($0.timeIntervalSince(date)) < abs($1.timeIntervalSince(date))
            }) else { return }
            selectedDay = utcDay(closest)
        }
    }

    private func usageSummary(_ report: UsageReport) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(LocalizedStringKey(usageMode.label)).font(.headline)
                Spacer()
                Button { showTable.toggle() } label: {
                    Image(systemName: showTable ? "chart.xyaxis.line" : "tablecells")
                        .frame(width: 44, height: 44).background(.white.opacity(0.14), in: Circle())
                }.buttonStyle(.borderless)
                    .accessibilityLabel(Text(LocalizedStringKey(showTable ? "Show chart" : "Show usage table")))
            }
            Text(usageText(report.totals, mode: usageMode))
                .font(.largeTitle.bold()).monospacedDigit().minimumScaleFactor(0.6)
            if usageMode.isPartial(report.totals) {
                Label("Partial data", systemImage: "exclamationmark.circle").font(.subheadline.weight(.semibold))
            }
        }.foregroundStyle(.white).padding(.vertical, 6)
    }

    private func usageRow(_ group: UsageGroup, on day: String) -> some View {
        let point = group.series.first { $0.date == day }?.stats
        return DisclosureGroup {
            if let point {
                LabeledContent("Requests", value: point.requests.formatted())
                if point.unmetered > 0 {
                    LabeledContent("Unmetered requests", value: point.unmetered.formatted())
                }
                if point.uncertain > 0 {
                    LabeledContent("Uncertain requests", value: point.uncertain.formatted())
                }
                LabeledContent("Input tokens", value: point.inputTokens.map { $0.formatted() } ?? localized("Not reported"))
                LabeledContent("Output tokens", value: point.outputTokens.map { $0.formatted() } ?? localized("Not reported"))
            } else {
                Text("Not reported")
            }
        } label: {
            LabeledContent {
                Text(usageText(point, mode: usageMode)).monospacedDigit().foregroundStyle(KeyalaStyle.cream)
            } label: {
                Text(group.label).font(.headline)
                if usageMode.isPartial(point) { Text("Partial data").foregroundStyle(KeyalaStyle.warning) }
            }
            .frame(minHeight: 44)
        }
    }

    private var periodPicker: some View {
        Picker("Usage period", selection: $period) {
            ForEach(UsageRange.allCases) { Text($0.title).tag($0) }
        }
    }

    private var dayControls: some View {
        HStack {
            Button { move(-1) } label: {
                Image(systemName: "chevron.left").frame(minWidth: 44, minHeight: 44)
            }.accessibilityLabel("Previous day").disabled((dayIndex ?? 0) == 0)
            Picker("UTC day", selection: $selectedDay) {
                ForEach(days, id: \.self) { Text($0).tag(Optional($0)) }
            }.labelsHidden().accessibilityLabel("UTC day").frame(maxWidth: .infinity)
            Button { move(1) } label: {
                Image(systemName: "chevron.right").frame(minWidth: 44, minHeight: 44)
            }.accessibilityLabel("Next day").disabled((dayIndex ?? days.count) >= days.count - 1)
        }.buttonStyle(.borderless)
    }

    private func move(_ offset: Int) {
        guard let dayIndex, days.indices.contains(dayIndex + offset) else { return }
        selectedDay = days[dayIndex + offset]
    }

    private struct ChartSample: Identifiable {
        let series: String
        let run: String
        let date: Date
        let lower: Double
        let upper: Double
        var id: String { "\(run)-\(date.timeIntervalSince1970)" }
    }

    private func chart(_ report: UsageReport) -> some View {
        let colors: [Color] = [KeyalaStyle.teal, .blue, .orange, .purple, .pink, KeyalaStyle.muted]
        let groups = Array(report.groups.prefix(5).enumerated())
        let chartCount = min(report.groups.count, colors.count)
        let samples = samples(report)
        let start = utcDate(report.period.from) ?? .now
        let end = utcDate(report.period.to) ?? start.addingTimeInterval(86_400)
        return VStack(alignment: .leading, spacing: 12) {
            Chart {
                ForEach(samples) { sample in
                    AreaMark(
                        x: .value("UTC day", sample.date),
                        yStart: .value("Lower usage", sample.lower),
                        yEnd: .value(localized(usageMode.unit), sample.upper),
                        series: .value("Series", sample.run)
                    )
                    .foregroundStyle(by: .value("Group", sample.series))
                    PointMark(x: .value("UTC day", sample.date), y: .value(localized(usageMode.unit), sample.upper))
                        .foregroundStyle(by: .value("Group", sample.series))
                        .symbolSize(8)
                }
                if let selectedDay, let date = utcDate(selectedDay) {
                    RuleMark(x: .value("UTC day", date)).foregroundStyle(KeyalaStyle.muted)
                }
            }
            .chartYAxisLabel(localized(usageMode.unit))
            .chartXScale(domain: start...max(end, start.addingTimeInterval(86_400)))
            .chartXAxis {
                AxisMarks(values: .automatic(desiredCount: 4)) {
                    AxisGridLine()
                    AxisValueLabel(format: .dateTime.month(.abbreviated).day())
                }
            }
            .chartForegroundStyleScale(
                domain: (0..<chartCount).map { String($0) },
                range: Array(colors.prefix(chartCount))
            )
            .environment(\.timeZone, .gmt)
            .chartLegend(.hidden)
            .chartXSelection(value: $selectedDate)
            .frame(minHeight: 180)
            .accessibilityHidden(true)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: dynamicTypeSize.isAccessibilitySize ? 220 : 128), alignment: .leading)], spacing: 8) {
                ForEach(groups, id: \.offset) { index, group in
                    Label {
                        Text(group.label)
                    } icon: {
                        Circle().fill(colors[index]).frame(width: 10, height: 10)
                    }
                }
                if report.groups.count > 5 {
                    Label { Text("Other") } icon: { Circle().fill(KeyalaStyle.muted).frame(width: 10, height: 10) }
                }
            }.font(.subheadline)
        }
    }

    private func samples(_ report: UsageReport) -> [ChartSample] {
        var totals: [String: Double] = [:]
        var samples: [ChartSample] = []
        var layers = report.groups.prefix(5).map { group in
            Dictionary(group.series.compactMap { point in
                usageMode.chartValue(point.stats).map { (point.date, $0) }
            }, uniquingKeysWith: { first, _ in first })
        }
        if report.groups.count > 5 {
            var other: [String: Double] = [:]
            for point in report.groups.dropFirst(5).flatMap(\.series) {
                if let amount = usageMode.chartValue(point.stats) { other[point.date, default: 0] += amount }
            }
            layers.append(other)
        }
        for (index, layer) in layers.enumerated() {
            var run = 0
            for day in days {
                guard let amount = layer[day], let date = utcDate(day) else {
                    run += 1
                    continue
                }
                let lower = totals[day, default: 0]
                let upper = lower + amount
                totals[day] = upper
                samples.append(ChartSample(series: String(index), run: "\(index)-\(run)", date: date, lower: lower, upper: upper))
            }
        }
        return samples
    }

    private func load() async {
        let dates = period.dates
        let generation = store.contextGeneration
        errorMessage = nil
        report = nil
        selectedDate = nil
        selectedDay = nil
        do {
            let loaded = try await store.usage(from: dates.from, to: dates.to, provider: provider, groupBy: provider == nil ? "vendor" : "key", keyID: keyID)
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            selectedDay = loaded.series.last?.date
            report = loaded
        } catch {
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            errorMessage = error.localizedDescription
        }
    }
}

private struct StatementHistoryView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var records: [StatementRecord] = []
    @State private var nextCursor: String?
    @State private var drafting = false
    @State private var loading = false
    @State private var errorMessage: String?
    @State private var reload = 0

    var body: some View {
        List {
            Section {
                Button { drafting = true } label: { Label("Create statement", systemImage: "plus") }
                    .disabled(store.demoMode || store.account == nil)
                Text("Statements use Keyala’s calculated usage and are kept for 90 days.")
                    .font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
            Section("Statement history") {
                ForEach(records) { record in
                    NavigationLink {
                        StatementDetailView(id: record.id) { reload += 1 }
                    } label: {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(record.userLabel ?? (record.number ?? record.id)).font(.headline)
                            Text(record.issuedAt.asDate).font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                        }
                    }
                }
                if let nextCursor {
                    Button("Load more") { Task { await load(before: nextCursor) } }.disabled(loading)
                }
                if loading { ProgressView() }
                if let errorMessage {
                    Text(errorMessage).foregroundStyle(KeyalaStyle.warning)
                    Button("Retry") { reload += 1 }
                } else if !loading && records.isEmpty {
                    Text("No statements yet.").foregroundStyle(KeyalaStyle.muted)
                }
            }
        }
        .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
        .localizedNavigationTitle("Usage statements").navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: $drafting, onDismiss: { reload += 1 }) { StatementCreateView() }
        .task(id: "\(store.contextGeneration):\(reload)") { await load() }
        .refreshable { await load() }
        .onChange(of: store.contextGeneration) { _, _ in records = []; drafting = false; dismiss() }
    }

    private func load(before: String? = nil) async {
        guard store.account != nil, !store.demoMode else { return }
        let generation = store.contextGeneration
        loading = true
        errorMessage = nil
        defer { if generation == store.contextGeneration { loading = false } }
        do {
            let page = try await store.statements(before: before)
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            if before == nil { records = page.items }
            else {
                let seen = Set(records.map(\.id))
                records.append(contentsOf: page.items.filter { !seen.contains($0.id) })
            }
            nextCursor = page.nextCursor
        } catch {
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            errorMessage = error.localizedDescription
        }
    }
}

private struct StatementCreateView: View {
    private enum Scope: String, CaseIterable, Identifiable {
        case all, vendor, project, key, app
        var id: Self { self }
        var title: LocalizedStringKey {
            switch self {
            case .all: "All Keyala usage"
            case .vendor: "Provider"
            case .project: "Project"
            case .key: "Key"
            case .app: "App"
            }
        }
    }
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.locale) private var locale
    @State private var start: Date
    @State private var end: Date
    @State private var scope = Scope.all
    @State private var scopeID: String?
    @State private var scopedApps: [StatementApp] = []
    @State private var availableApps: [StatementApp] = []
    @State private var selectedApps: Set<String> = []
    @State private var loadedQuery: ScopeQuery?
    @State private var loadingOptions = true
    @State private var optionsError: String?
    @State private var optionsRetry = 0
    @State private var includeCSV = false
    @State private var language = "en"
    @State private var granularity = "key_app_model"
    @State private var userLabel = ""
    @State private var issueError: String?
    @State private var issuing = false
    @State private var issuedID: String?
    @State private var showIssued = false

    init() {
        let calendar = usageCalendar
        let today = calendar.startOfDay(for: .now)
        let monthStart = calendar.dateInterval(of: .month, for: today)?.start ?? today
        _start = State(initialValue: calendar.date(byAdding: .month, value: -1, to: monthStart) ?? monthStart)
        _end = State(initialValue: calendar.date(byAdding: .day, value: -1, to: monthStart) ?? today)
    }

    private struct ScopeQuery: Equatable {
        let generation: Int
        let from: String
        let to: String
        let scope: Scope
        let id: String?
        let retry: Int
    }

    private var todayUTC: Date { usageCalendar.startOfDay(for: .now) }
    private var lastAllowedDay: Date {
        let last = usageCalendar.date(byAdding: .day, value: 365, to: start) ?? start
        return min(todayUTC, last)
    }

    private var query: ScopeQuery {
        let exclusiveEnd = usageCalendar.date(byAdding: .day, value: 1, to: end) ?? end
        return ScopeQuery(generation: store.contextGeneration, from: utcDay(start), to: utcDay(exclusiveEnd),
                          scope: scope, id: scope == .all ? nil : scopeID, retry: optionsRetry)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section("Statement period (UTC)") {
                    DatePicker("First day", selection: $start, in: ...todayUTC, displayedComponents: .date)
                    DatePicker("Last day", selection: $end, in: start...lastAllowedDay, displayedComponents: .date)
                }
                Section("Statement scope") {
                    Picker("Scope", selection: $scope) {
                        ForEach(Scope.allCases) { Text($0.title).tag($0) }
                    }
                    if scope != .all {
                        Picker(scope.title, selection: $scopeID) {
                            Text("Choose a scope").tag(nil as String?)
                            ForEach(scopeChoices, id: \.id) { choice in
                                Text(choice.name).tag(Optional(choice.id))
                            }
                        }
                    }
                }
                appChecklist
                Section("Statement format") {
                    LabeledContent("PDF", value: localized("Required", locale: locale))
                    Toggle("Include CSV", isOn: $includeCSV)
                    Picker("Language", selection: $language) {
                        Text("English").tag("en")
                        Text("繁體中文").tag("zh-Hant")
                        Text("日本語").tag("ja")
                    }
                    Picker("Detail level", selection: $granularity) {
                        Text("Key, app and model").tag("key_app_model")
                        Text("Daily").tag("day")
                        Text("Per request").tag("request")
                    }
                    TextField("Statement label (optional)", text: $userLabel)
                }
                Section {
                    Button("Generate statement") { issue() }
                        .disabled(issuing || loadingOptions || loadedQuery != query || selectedApps.isEmpty || selectedApps.count > 100)
                    if issuing { ProgressView() }
                    if let issueError { Text(issueError).foregroundStyle(KeyalaStyle.warning) }
                }
            }
            .disabled(issuing)
            .environment(\.calendar, usageCalendar).environment(\.timeZone, .gmt)
            .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
            .localizedNavigationTitle("Create statement").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() }.disabled(issuing) } }
            .interactiveDismissDisabled(issuing)
            .onChange(of: scope) { _, _ in scopeID = nil }
            .onChange(of: start) { _, value in end = min(max(end, value), lastAllowedDay) }
            .onChange(of: store.contextGeneration) { _, _ in issuedID = nil; showIssued = false; dismiss() }
            .onAppear { language = locale.language.languageCode?.identifier == "ja" ? "ja" : (locale.language.languageCode?.identifier == "zh" ? "zh-Hant" : "en") }
            .task(id: query) { await loadOptions(query) }
            .navigationDestination(isPresented: $showIssued) {
                if let issuedID {
                    StatementDetailView(id: issuedID) { showIssued = false }
                }
            }
        }
    }

    private var scopeChoices: [(id: String, name: String)] {
        switch scope {
        case .all: []
        case .vendor:
            Set(Provider.allCases + store.providers.filter { $0.capabilities.contains("proxy") }.map(\.provider)).sorted { $0.title < $1.title }.map { ($0.rawValue, $0.title) }
        case .project:
            Set(store.keys.compactMap(\.project)).filter { !$0.isEmpty }.sorted().map { ($0, $0) }
        case .key:
            store.keys.filter { key in
                store.providers.first(where: { $0.provider == key.provider })?.capabilities.contains("proxy") ?? Provider.allCases.contains(key.provider)
            }.map { ($0.id, $0.selectionTitle) }
        case .app:
            scopedApps.map { ($0.id, $0.name) }
        }
    }

    private var appChecklist: some View {
        Section("Apps to include") {
            if loadingOptions {
                ProgressView("Loading apps…")
            } else if let optionsError {
                Text(optionsError).foregroundStyle(KeyalaStyle.warning)
                Button("Retry") { optionsRetry += 1 }
            } else if scope != .all && scopeID == nil {
                Text("Choose a scope").foregroundStyle(KeyalaStyle.muted)
            } else if availableApps.isEmpty {
                Text("No apps have Keyala usage for this scope and period.").foregroundStyle(KeyalaStyle.muted)
            } else {
                Button("Select all") { selectedApps = Set(availableApps.map(\.id)) }
                Button("Clear all") { selectedApps = [] }
                ForEach(availableApps) { app in
                    Toggle(isOn: Binding(get: { selectedApps.contains(app.id) }, set: { selected in
                        if selected { selectedApps.insert(app.id) } else { selectedApps.remove(app.id) }
                    })) { Text(app.name) }
                }
                let included = availableApps.filter { selectedApps.contains($0.id) }
                let costs = included.compactMap(\.costMicro)
                if !costs.isEmpty {
                    LabeledContent("Selected apps’ calculated usage", value: usageUSD(costs.reduce(0, +)))
                }
                LabeledContent("Selected apps’ requests", value: included.compactMap(\.requests).reduce(0, +).formatted())
                if selectedApps.count > 100 {
                    Text("Choose up to 100 apps.").foregroundStyle(KeyalaStyle.warning)
                }
                Text("Choose at least one app. Only selected apps appear in the statement.")
                    .font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
        }
    }

    private func draft(_ query: ScopeQuery, apps: [String] = []) -> StatementDraft {
        let label = userLabel.trimmingCharacters(in: .whitespacesAndNewlines)
        return StatementDraft(period: UsagePeriod(from: query.from, to: query.to),
                              scope: StatementScope(type: query.scope.rawValue, id: query.id),
                              appIDs: apps, formats: includeCSV ? ["pdf", "csv"] : ["pdf"],
                              language: language, granularity: granularity, userLabel: label.isEmpty ? nil : label)
    }

    private func loadOptions(_ query: ScopeQuery) async {
        loadingOptions = true
        optionsError = nil
        selectedApps = []
        availableApps = []
        loadedQuery = nil
        defer { if self.query == query && !Task.isCancelled { loadingOptions = false } }
        do {
            if query.scope == .app {
                let all = ScopeQuery(generation: query.generation, from: query.from, to: query.to, scope: .all, id: nil, retry: query.retry)
                let apps = try await store.statementOptions(draft(all))
                guard !Task.isCancelled, self.query == query else { return }
                scopedApps = apps.apps
            }
            guard query.scope == .all || query.id != nil else { return }
            let apps = try await store.statementOptions(draft(query))
            guard !Task.isCancelled, self.query == query else { return }
            availableApps = apps.apps
            selectedApps = Set(apps.apps.map(\.id))
            loadedQuery = query
        } catch {
            guard !Task.isCancelled, self.query == query else { return }
            optionsError = error.localizedDescription
        }
    }

    private func issue() {
        guard !issuing, loadedQuery == query, (1...100).contains(selectedApps.count) else { return }
        let request = draft(query, apps: selectedApps.sorted())
        let generation = store.contextGeneration
        issuing = true
        issueError = nil
        Task {
            defer { issuing = false }
            do {
                let result = try await store.issueStatement(request)
                guard generation == store.contextGeneration else { return }
                issuedID = result.id
                showIssued = true
            } catch {
                guard generation == store.contextGeneration else { return }
                issueError = error.localizedDescription
            }
        }
    }
}

private struct StatementDetailView: View {
    let id: String
    let onDelete: () -> Void
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var record: StatementRecord?
    @State private var pdf: Data?
    @State private var csv: Data?
    @State private var showingFiles = false
    @State private var export: ExportedStatement?
    @State private var confirmRemoval = false
    @State private var busy = false
    @State private var errorMessage: String?
    @State private var retry = 0

    var body: some View {
        List {
            if let record = record {
                Section {
                    LabeledContent("Statement number", value: (record.number ?? record.id))
                    if let label = record.userLabel { LabeledContent("Statement label", value: label) }
                    LabeledContent("Issued", value: record.issuedAt.asDate)
                    LabeledContent("Expires", value: record.expiresAt.asDate)
                    if record.totals.metered > 0 {
                        LabeledContent("Calculated usage", value: usageUSD(record.totals.knownCostMicro))
                    }
                    if record.provisional { Text("Includes an unfinished UTC day").foregroundStyle(KeyalaStyle.warning) }
                }
                if let pdf {
                    Section("PDF preview") {
                        StatementPDFPreview(data: pdf)
                            .frame(height: 440)
                            .accessibilityLabel("Usage statement PDF")
                        ShareLink(item: StatementPDF(data: pdf, name: (record.number ?? record.id)),
                                  preview: SharePreview((record.number ?? record.id))) {
                            Label("Share PDF", systemImage: "square.and.arrow.up")
                        }
                        Button("Save PDF to Files") { save(pdf, format: .pdf) }
                    }
                }
                if record.formats.contains("csv") {
                    Section("CSV") {
                        if let csv {
                            ShareLink(item: StatementCSV(data: csv, name: (record.number ?? record.id)),
                                      preview: SharePreview((record.number ?? record.id))) {
                                Label("Share CSV", systemImage: "square.and.arrow.up")
                            }
                            Button("Save CSV to Files") { save(csv, format: .commaSeparatedText) }
                        } else {
                            Button("Download CSV") { run { csv = try await store.statementFile(id: id, format: "csv") } }
                                .disabled(busy)
                        }
                    }
                }
                Section {
                    Button("Delete statement", role: .destructive) { confirmRemoval = true }.disabled(busy)
                }
            }
            if busy { ProgressView() }
            if let errorMessage {
                Text(errorMessage).foregroundStyle(KeyalaStyle.warning)
                if pdf == nil { Button("Retry") { retry += 1 } }
            }
        }
        .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
        .localizedNavigationTitle("Usage statement").navigationBarTitleDisplayMode(.inline)
        .task(id: retry) { await load() }
        .fileExporter(isPresented: $showingFiles, document: export, contentType: export?.format ?? .pdf,
                      defaultFilename: record.map { $0.number ?? $0.id }) { result in
            if case .failure(let error) = result { errorMessage = error.localizedDescription }
            export = nil
        }
        .confirmationDialog("Delete this statement?", isPresented: $confirmRemoval, titleVisibility: .visible) {
            Button("Delete statement", role: .destructive) {
                run {
                    try await store.deleteStatement(id: id)
                    onDelete()
                    dismiss()
                }
            }
        } message: { Text("The saved PDF and CSV will be removed from Keyala.") }
        .onChange(of: store.contextGeneration) { _, _ in
            record = nil
            pdf = nil
            csv = nil
            export = nil
            showingFiles = false
            dismiss()
        }
    }

    private func save(_ data: Data, format: UTType) {
        export = ExportedStatement(data: data, format: format)
        showingFiles = true
    }

    private func load() async {
        guard !busy else { return }
        let generation = store.contextGeneration
        busy = true
        errorMessage = nil
        defer { busy = false }
        do {
            let summary = try await store.statement(id: id)
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            record = summary
            let data = try await store.statementFile(id: id, format: "pdf")
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            guard PDFDocument(data: data) != nil else { throw CocoaError(.fileReadCorruptFile) }
            pdf = data
        } catch {
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            errorMessage = error.localizedDescription
        }
    }

    private func run(_ operation: @escaping () async throws -> Void) {
        guard !busy else { return }
        let generation = store.contextGeneration
        busy = true
        errorMessage = nil
        Task {
            defer { busy = false }
            do { try await operation() }
            catch {
                guard generation == store.contextGeneration else { return }
                errorMessage = error.localizedDescription
            }
        }
    }
}

private struct StatementPDFPreview: UIViewRepresentable {
    let data: Data

    func makeUIView(context: Context) -> PDFView {
        let view = PDFView()
        view.autoScales = true
        view.displayMode = .singlePageContinuous
        view.document = PDFDocument(data: data)
        return view
    }

    func updateUIView(_ view: PDFView, context: Context) {}
}

private struct StatementPDF: Transferable {
    let data: Data
    let name: String
    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .pdf) { $0.data }.suggestedFileName { $0.name }
    }
}

private struct StatementCSV: Transferable {
    let data: Data
    let name: String
    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .commaSeparatedText) { $0.data }.suggestedFileName { $0.name }
    }
}

private struct ExportedStatement: FileDocument {
    static var readableContentTypes: [UTType] { [.pdf, .commaSeparatedText] }
    let data: Data
    let format: UTType

    init(data: Data, format: UTType) {
        self.data = data
        self.format = format
    }

    init(configuration: ReadConfiguration) throws {
        guard let data = configuration.file.regularFileContents else { throw CocoaError(.fileReadCorruptFile) }
        self.data = data
        format = configuration.contentType
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}

struct UsageConnectionsView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var selectedKeyID: String?
    @State private var addingKey: Provider?
    @State private var consentKey: KeyRecord?
    @State private var disconnecting: UsageConnection?
    @State private var loading = false
    @State private var busy = false
    @State private var errorMessage: String?

    private var providers: [ProviderDefinition] {
        store.providers.filter { $0.capabilities.contains("usage_connection") }
    }
    private var availableKeys: [KeyRecord] {
        let supported = Set(providers.map(\.provider))
        let connected = Set(store.usageConnections.map(\.keyID))
        return store.keys.filter { $0.status == "active" && supported.contains($0.provider) && !connected.contains($0.id) }
    }

    var body: some View {
        Form {
            Section {
                Text("Sync reads provider usage through Keyala using a key you already saved. You choose when to sync.")
                    .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                if store.usageConnections.contains(where: { $0.scope == .account }) {
                    Text("Readings from providers are separate from Keyala’s calculated usage. Account readings can repeat across keys.")
                        .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                }
                if !availableKeys.isEmpty {
                    Picker("Choose a key", selection: $selectedKeyID) {
                        Text("Choose a key").tag(nil as String?)
                        ForEach(availableKeys) { key in
                            Text("\(key.provider.title) / \(key.selectionTitle)").tag(Optional(key.id))
                        }
                    }
                    Button("Enable usage tracking for this key") {
                        consentKey = availableKeys.first { $0.id == selectedKeyID }
                    }.disabled(!availableKeys.contains { $0.id == selectedKeyID })
                } else if !loading {
                    Text(providers.isEmpty
                         ? "Supported providers are unavailable. Refresh to try again."
                         : "Add a supported key to enable usage tracking.").foregroundStyle(KeyalaStyle.muted)
                }
                ForEach(providers) { provider in
                    Button {
                        addingKey = provider.provider
                    } label: {
                        Label("Add a key for \(provider.name)", systemImage: "plus")
                    }
                    if !store.usageConnections.contains(where: { $0.vendor == provider.provider }) {
                        SpeechAvailability(provider: provider.provider)
                    }
                }
            }.disabled(loading || busy)
            ForEach(store.usageConnections) { connection in
                Section {
                    UsageObservation(connection: connection)
                    Button("Sync provider usage") { run { try await store.syncUsageConnection(id: connection.id) } }
                    Button("Disconnect usage tracking", role: .destructive) { disconnecting = connection }
                }.disabled(loading || busy)
            }
            if loading || busy { ProgressView() }
            if let errorMessage {
                Section {
                    Text(errorMessage).foregroundStyle(KeyalaStyle.warning)
                    Button("Refresh connections") { Task { await load() } }.disabled(loading || busy)
                }
            }
        }
        .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
        .localizedNavigationTitle("Provider usage connections").navigationBarTitleDisplayMode(.inline)
        .task(id: store.contextGeneration) { await load() }
        .refreshable { await load() }
        .sheet(item: $addingKey) { provider in KeyEditorView(provider: provider, fixedProvider: true) }
        .confirmationDialog("Enable usage tracking?", isPresented: Binding(
            get: { consentKey != nil }, set: { if !$0 { consentKey = nil } }
        ), titleVisibility: .visible) {
            if let key = consentKey {
                Button("Enable usage tracking for this key") {
                    consentKey = nil
                    run {
                        try await store.enableUsageConnection(keyID: key.id)
                        selectedKeyID = nil
                    }
                }
            }
        } message: {
            Text("When you tap Sync, Keyala will send this saved key to its provider to read usage and store the latest reading.")
        }
        .confirmationDialog("Disconnect usage tracking?", isPresented: Binding(
            get: { disconnecting != nil }, set: { if !$0 { disconnecting = nil } }
        ), titleVisibility: .visible) {
            if let connection = disconnecting {
                Button("Disconnect usage tracking", role: .destructive) {
                    disconnecting = nil
                    run { try await store.disconnectUsageConnection(id: connection.id) }
                }
            }
        } message: {
            Text("This removes the imported reading from Keyala. Your key and provider account stay active.")
        }
        .onChange(of: store.contextGeneration) { _, _ in
            selectedKeyID = nil
            addingKey = nil
            consentKey = nil
            disconnecting = nil
            errorMessage = nil
            dismiss()
        }
    }

    private func load() async {
        guard !loading, !busy else { return }
        let generation = store.contextGeneration
        loading = true
        errorMessage = nil
        defer { if generation == store.contextGeneration { loading = false } }
        if providers.isEmpty { await store.refresh() }
        do { try await store.loadUsageConnections() }
        catch {
            guard !Task.isCancelled, generation == store.contextGeneration else { return }
            errorMessage = error.localizedDescription
        }
    }

    private func run(_ operation: @escaping () async throws -> Void) {
        guard !busy else { return }
        let generation = store.contextGeneration
        busy = true
        errorMessage = nil
        Task {
            defer { if generation == store.contextGeneration { busy = false } }
            do { try await operation() }
            catch {
                guard generation == store.contextGeneration else { return }
                errorMessage = error.localizedDescription
            }
        }
    }
}

private struct UsageObservation: View {
    let connection: UsageConnection
    @Environment(\.locale) private var locale

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(connection.vendor.title).font(.headline)
            SpeechAvailability(provider: connection.vendor)
            Text("\(connection.keyName) / ••••\(connection.keyLast4)").font(.subheadline)
            Text(connection.scope == .key ? "Key scope" : "Whole account scope")
                .font(.footnote).foregroundStyle(KeyalaStyle.muted)
            if let snapshot = connection.latest {
                LabeledContent("Provider source") {
                    switch snapshot.source {
                    case "openrouter:key": Text("OpenRouter key metadata")
                    case "elevenlabs:subscription": Text("ElevenLabs subscription")
                    default: Text(snapshot.source)
                    }
                }
                LabeledContent("Last synced", value: snapshot.syncedAt.asDate)
                if snapshot.isStale(at: .now) {
                    Label("Reading is older than 24 hours", systemImage: "clock.badge.exclamationmark")
                        .font(.footnote).foregroundStyle(KeyalaStyle.warning)
                }
                LabeledContent(snapshot.unit == .usd ? "Cumulative usage" : "Subscription usage",
                               value: amount(snapshot.used, unit: snapshot.unit))
                LabeledContent(snapshot.unit == .usd ? "Key spending limit" : "Character limit",
                               value: amount(snapshot.limit, unit: snapshot.unit))
                LabeledContent(snapshot.unit == .usd ? "Remaining key spending limit" : "Remaining characters",
                               value: amount(snapshot.remaining, unit: snapshot.unit))
                if let reset = snapshot.resetAt { LabeledContent("Next reset", value: reset.asDate) }
                Text("Shown in the provider’s unit. No conversion rate is available.")
                    .font(.footnote).foregroundStyle(KeyalaStyle.muted)
            } else {
                Text("No provider reading yet.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
        }
    }

    private func amount(_ value: Decimal?, unit: ProviderUsageSnapshot.Unit) -> String {
        guard let value else { return localized("Unknown", locale: locale) }
        switch unit {
        case .usd:
            return value.formatted(.currency(code: "USD").precision(.fractionLength(2...6)).locale(locale))
        case .characters:
            let count = value.formatted(.number.precision(.fractionLength(0)).locale(locale))
            let template = localized("%@ characters", locale: locale)
            return String(format: template, locale: locale, count)
        }
    }
}
