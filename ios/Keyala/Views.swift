import SwiftUI
import Combine
import AuthenticationServices
import VisionKit
import AVFoundation
import LocalAuthentication
import UserNotifications
import UIKit

struct PageHeader: View {
    let eyebrow: String
    let title: String
    let subtitle: String
    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            if !eyebrow.isEmpty { Text(LocalizedStringKey(eyebrow)).font(.subheadline.weight(.medium)).foregroundStyle(KeyalaStyle.teal) }
            Text(LocalizedStringKey(title)).font(.system(size: 34, weight: .bold)).foregroundStyle(KeyalaStyle.cream)
            Text(LocalizedStringKey(subtitle)).font(.subheadline).foregroundStyle(KeyalaStyle.muted)
        }.frame(maxWidth: .infinity, alignment: .leading).padding(.bottom, 10)
    }
}

struct Card<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View { content.padding(16).frame(maxWidth: .infinity, alignment: .leading).background(KeyalaStyle.panel, in: RoundedRectangle(cornerRadius: 16, style: .continuous)).overlay(RoundedRectangle(cornerRadius: 16).stroke(KeyalaStyle.line, lineWidth: 0.5)) }
}

struct InfoBanner: View {
    var areas: [NoticeArea]? = nil
    @EnvironmentObject private var store: AppStore
    var body: some View {
        if let message = store.infoMessage, areas == nil || store.infoArea == nil || areas!.contains(store.infoArea!) {
            Button { store.infoMessage = nil } label: {
                HStack(alignment: .top, spacing: 10) { Image(systemName: "info.circle.fill").foregroundStyle(KeyalaStyle.teal); Text(message).font(.footnote).foregroundStyle(KeyalaStyle.cream); Spacer() }.padding(12).background(KeyalaStyle.teal.opacity(0.12), in: RoundedRectangle(cornerRadius: 14))
            }.buttonStyle(.plain)
        }
    }
}

struct InboxView: View {
    @EnvironmentObject private var store: AppStore
    @AppStorage("allowSwipeOnce") private var allowSwipeOnce = false
    @State private var showHistory = false
    @State private var recentID: String?
    @State private var selected: RequestRecord?
    @State private var decidingIDs: Set<String> = []
    init(initialHistory: Bool = false) { _showHistory = State(initialValue: initialHistory) }
    private var visible: [RequestRecord] { showHistory ? store.requests.filter { $0.status != "pending" }.sorted { $0.id == recentID && $1.id != recentID } : store.requests.filter { $0.status == "pending" } }

    var body: some View {
        List {
            Section {
                ViewThatFits(in: .horizontal) {
                    HStack { R6PageTitle(title: "Inbox").fixedSize(); Spacer(); unreadSummary.fixedSize() }
                    VStack(alignment: .leading) { R6PageTitle(title: "Inbox"); unreadSummary }
                }
                InfoBanner(areas: [.requests, .developer])
                Picker("Request list", selection: Binding(get: { showHistory }, set: {
                    showHistory = $0
                    recentID = nil
                })) {
                    Text("Waiting").tag(false)
                    Text("Activity").tag(true)
                }.pickerStyle(.segmented)
                    .modifier(R6SwipeReservedArea())
            }.listRowBackground(Color.clear).listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0)).listRowSeparator(.hidden)
            if !showHistory {
                Section {
                    Button { NotificationCenter.default.post(name: .keyalaConnectApp, object: ConnectEntry.scan) } label: {
                        Label("Scan Keyala QR", systemImage: "qrcode.viewfinder").font(.headline).frame(maxWidth: .infinity).padding(.vertical, 6)
                    }.foregroundStyle(KeyalaStyle.buttonText).listRowBackground(KeyalaStyle.teal)
                }
            }
            if !showHistory && store.keys.isEmpty {
                Section {
                    VStack(alignment: .leading, spacing: 12) {
                        Text("Add your first provider").font(.headline)
                        Text("Set up a provider once, then choose which apps can use it.").font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                        Button("Add a provider") { NotificationCenter.default.post(name: .keyalaOpenKeys, object: nil) }.buttonStyle(.borderedProminent)
                    }.padding(.vertical, 8)
                }.listRowBackground(KeyalaStyle.panel)
            } else if !showHistory && store.grants.isEmpty {
                Section {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Connect your first app").font(.headline)
                        Text("Scan the QR on an app’s website. You’ll review who is asking before allowing access.").font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                    }.padding(.vertical, 8)
                }.listRowBackground(KeyalaStyle.panel)
            } else if visible.isEmpty {
                Section {
                    ContentUnavailableView(showHistory ? "No activity yet" : "You’re all caught up", systemImage: showHistory ? "clock" : "checkmark.circle", description: Text(showHistory ? "Past requests and responses will appear here." : "Requests that need your permission will appear here."))
                }.listRowBackground(Color.clear)
            }
            if !visible.isEmpty {
                Section(showHistory ? "Recent activity" : "\(visible.count) waiting for you") {
                    ForEach(visible) { request in
                        Button { selected = request } label: { RequestCard(request: request, unread: store.isUnread(request)) }.buttonStyle(.plain)
                            .accessibilityValue(store.isUnread(request) ? Text("Unread") : Text(""))
                            .modifier(R6SwipeReservedArea(enabled: allowSwipeOnce))
                            .listRowBackground(KeyalaStyle.panel)
                            .swipeActions(edge: .leading, allowsFullSwipe: false) {
                                if allowSwipeOnce && request.status == "pending" {
                                    if request.canApproveWithSwipe {
                                        Button { allowOnce(request) } label: { Label("Allow once", systemImage: "checkmark") }.tint(KeyalaStyle.teal).disabled(decidingIDs.contains(request.id))
                                    } else {
                                        Button { selected = request } label: { Label("Review", systemImage: "doc.text.magnifyingglass") }.tint(KeyalaStyle.teal)
                                    }
                                }
                            }
                    }
                }
            }
            if showHistory && !store.demoMode {
                Section {
                    if let error = store.olderRequestsError { Text(error).font(.footnote).foregroundStyle(KeyalaStyle.warning) }
                    if store.isLoadingOlderRequests { ProgressView("Loading older requests…") }
                    else if store.hasOlderRequests {
                        Button(store.olderRequestsError == nil ? "Load older requests" : "Try again") { Task { await store.loadOlderRequests() } }
                    } else if !store.requests.isEmpty {
                        Text("You’ve reached the beginning of your activity.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    }
                }.listRowBackground(Color.clear)
            }
        }.listStyle(.insetGrouped).scrollContentBackground(.hidden).background(KeyalaStyle.navy)
            .modifier(R6PageSwipe(tab: 0))
            .navigationTitle("").navigationBarTitleDisplayMode(.inline)
            .refreshable { await store.refresh() }
            .onAppear { Task { await store.refresh() } }
            .sheet(item: $selected) { item in
                RequestDetailView(request: request(for: item), returned: { history in
                    guard selected?.id == item.id else { return }
                    recentID = history ? item.id : nil
                    showHistory = history
                    selected = nil
                })
            }
            .onChange(of: store.pendingRequestID) { _, _ in openNotificationRequest() }
            .onChange(of: store.requests.map(\.id)) { _, _ in openNotificationRequest() }
            .onChange(of: store.contextGeneration) { _, _ in selected = nil; decidingIDs = [] }
            .onAppear { openNotificationRequest() }
    }
    @ViewBuilder private var unreadSummary: some View {
        if let label = store.unreadLabel {
            HStack(spacing: 6) {
                Text("Unread").font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                Text(verbatim: label).font(.caption.bold()).monospacedDigit().foregroundStyle(.white)
                    .padding(.horizontal, 6).padding(.vertical, 3).frame(minWidth: 22, minHeight: 22)
                    .background(Color(red: 0.76, green: 0.12, blue: 0.20), in: Capsule())
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(String(format: localized("Unread requests: %@"), String(store.unread))))
        }
    }

    private func allowOnce(_ request: RequestRecord) {
        guard allowSwipeOnce, request.canApproveWithSwipe, !decidingIDs.contains(request.id) else { selected = request; return }
        decidingIDs.insert(request.id)
        Task { await store.decide(request, approve: true, policy: .once); decidingIDs.remove(request.id) }
    }
    private func openNotificationRequest() {
        guard let id = store.pendingRequestID, let item = store.requests.first(where: { $0.id == id }) else { return }
        showHistory = item.status != "pending"
        selected = item
        store.pendingRequestID = nil
    }
    private func request(for item: RequestRecord) -> RequestRecord { store.requests.first(where: { $0.id == item.id }) ?? item }
}

struct ModeBanner: View {
    @EnvironmentObject private var store: AppStore

    var body: some View {
        if store.demoMode || store.serverURL != AppPreferences.productionURL {
            Text("DEV").font(.caption2.weight(.semibold)).foregroundStyle(KeyalaStyle.warning)
                .padding(.horizontal, 6).padding(.vertical, 3)
                .background(RoundedRectangle(cornerRadius: 5).strokeBorder(KeyalaStyle.warning.opacity(0.65), lineWidth: 1))
                .accessibilityLabel(store.demoMode ? "Sample data: offline, no provider calls or charges" : "Development server")
                .accessibilityValue(store.demoMode ? "" : store.serverHost)
        }
    }
}

struct RequestCard: View {
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    let request: RequestRecord
    let unread: Bool
    private var rowLayout: AnyLayout {
        dynamicTypeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 12)) : AnyLayout(HStackLayout(alignment: .top, spacing: 12))
    }
    private var displayedAmount: String {
        if request.isAgent {
            if request.status == "completed", let actual = request.actualCostMicrousd {
                return String(format: "$%.3f", Double(actual) / 1_000_000)
            }
            return String(format: "$%.2f", Double(request.estimatedCostMicrousd) / 1_000_000)
        }
        return request.status == "completed" ? request.actualUSD : request.estimatedUSD
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
        rowLayout {
            Group {
                if request.isAgent { AgentTerminalTile(size: 38) }
                else {
                    Text(String(request.appName.prefix(1)).uppercased()).font(.headline).foregroundStyle(KeyalaStyle.teal)
                        .frame(width: 38, height: 38).background(KeyalaStyle.teal.opacity(0.10), in: RoundedRectangle(cornerRadius: 11))
                }
            }.overlay(alignment: .topTrailing) {
                if unread {
                    Circle().fill(KeyalaStyle.teal).frame(width: 10, height: 10)
                        .overlay(Circle().stroke(KeyalaStyle.panel, lineWidth: 2)).offset(x: 2, y: -2)
                }
            }.accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 5) {
                if request.isAgent {
                    Text(request.clientLabel?.isEmpty == false ? request.clientLabel ?? request.appName : request.appName).font(.headline).foregroundStyle(KeyalaStyle.cream).lineLimit(2)
                    Text("Local agent").font(.caption2.weight(.medium)).foregroundStyle(KeyalaStyle.teal)
                        .padding(.horizontal, 6).padding(.vertical, 2).background(KeyalaStyle.teal.opacity(0.12), in: Capsule())
                } else { Text(request.appName).font(.headline).foregroundStyle(KeyalaStyle.cream).lineLimit(2) }
                HStack(spacing: 5) {
                    ProviderMark(provider: request.provider, size: 16).accessibilityHidden(true)
                    Text(request.isAgent ? request.model : request.provider.title).font(.subheadline).foregroundStyle(KeyalaStyle.muted).lineLimit(1)
                }
                if !request.isAgent || request.status != "pending" {
                    Text(request.status == "pending" ? "Tap to review what it sends" : request.createdAt.asDate).font(.caption).foregroundStyle(KeyalaStyle.muted)
                }
            }
            if !dynamicTypeSize.isAccessibilitySize { Spacer(minLength: 6) }
            VStack(alignment: dynamicTypeSize.isAccessibilitySize ? .leading : .trailing, spacing: 5) {
                Text(request.isAgent && request.status == "uncertain" ? String(format: localized("%@ est."), displayedAmount) : displayedAmount).font(.subheadline.weight(.semibold)).monospacedDigit().foregroundStyle(KeyalaStyle.cream)
                if !request.isAgent { Text(request.status == "completed" ? "Actual" : "Estimated").font(.caption2).foregroundStyle(KeyalaStyle.muted) }
                if request.status != "pending" || request.isAgent { StatusPill(status: request.status, isAgent: request.isAgent) }
            }
        }.padding(.vertical, 8).contentShape(Rectangle())
        if request.isAgent && request.status == "uncertain" {
            Label("Uncertain: final cost unknown. Not retried.", systemImage: "exclamationmark.triangle")
                .font(.caption).foregroundStyle(KeyalaStyle.warning).fixedSize(horizontal: false, vertical: true)
        }
        }
    }
}

struct StatusPill: View {
    let status: String
    var isAgent = false
    var color: Color { status == "pending" ? KeyalaStyle.warning : (["completed", "approved"].contains(status) ? KeyalaStyle.teal : KeyalaStyle.muted) }
    private var label: String {
        let label: String
        if isAgent {
            switch status {
            case "pending": label = "Pending"
            case "completed": label = "Done"
            case "approved", "sending": label = "In progress"
            default: label = status.capitalized
            }
        } else { label = status == "pending" ? "Needs review" : status.capitalized }
        return label
    }
    var body: some View { Text(LocalizedStringKey(label)).font(.caption2.weight(.semibold)).foregroundStyle(color).padding(.horizontal, 8).padding(.vertical, 4).background(color.opacity(0.10), in: Capsule()) }
}

private struct AgentTerminalTile: View {
    var size: CGFloat = 56
    var body: some View {
        Image(systemName: "terminal")
            .font(.system(size: size * 0.42, weight: .medium))
            .foregroundStyle(KeyalaStyle.teal)
            .frame(width: size, height: size)
            .background(KeyalaStyle.teal.opacity(0.14), in: RoundedRectangle(cornerRadius: size * 0.28))
            .accessibilityLabel("Local agent")
    }
}

struct RequestDetailView: View {
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @AppStorage("requireDeviceAuthentication") private var requireDeviceAuthentication = false
    @ScaledMetric(relativeTo: .largeTitle) private var priceSize = 46
    @State private var showPolicy = false
    @State private var loadingDetail = false
    @State private var deciding = false
    @State private var decisionTask: Task<Void, Never>?
    @State private var responseExpanded = true
    @State private var fullRequestExpanded = false
    @State private var access = Policy.once
    @State private var policyCurrentDate = Date.now
    let request: RequestRecord
    var returned: (Bool) -> Void = { _ in }
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver
    @State private var approvedHere = false
    @State private var remaining = 0
    @State private var reporting = false
    private var counting: Bool {
        RequestHistory.shouldReturn(approvedHere: approvedHere, status: current.status, active: phase == .active, voiceOver: voiceOver)
    }
    private func stay() {
        if counting { approvedHere = false; remaining = 0 }
    }
    var showAccessOnAppear = false
    var expandFullRequestOnAppear = false
    var initialAccessPolicy = Policy.once
    private var current: RequestRecord { store.requests.first(where: { $0.id == request.id }) ?? request }
    private var agentCanReview: Bool { !current.isAgent || store.canReviewAgentRequest(current, at: policyCurrentDate) }
    private var decisionLayout: AnyLayout {
        dynamicTypeSize.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 10)) : AnyLayout(HStackLayout(spacing: 12))
    }
    private var accessTitle: String {
        switch access.mode {
        case "count": current.isAgent ? "Next calls" : "This and the next calls"
        case "budget": current.isAgent ? "Budget" : "Within a budget"
        case "trust": "Trust this app"
        default: "This call only"
        }
    }
    private var displayedEstimate: String {
        current.isAgent ? String(format: "$%.2f", Double(current.estimatedCostMicrousd) / 1_000_000) : current.estimatedUSD
    }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    VStack(spacing: 10) {
                        if current.isAgent {
                            AgentTerminalTile()
                            AgentIdentity(clientLabel: current.clientLabel, centered: true)
                        } else {
                            Text(String(current.appName.prefix(1)).uppercased())
                                .font(.title.bold()).foregroundStyle(KeyalaStyle.teal)
                                .frame(width: 60, height: 60).background(KeyalaStyle.teal.opacity(0.10), in: RoundedRectangle(cornerRadius: 17))
                            Text(current.appName).font(.title2.bold()).multilineTextAlignment(.center)
                        }
                        HStack(spacing: 6) {
                            if current.isAgent { Image(systemName: "arrow.right").accessibilityHidden(true) }
                            ProviderMark(provider: current.provider, size: 18).accessibilityHidden(true)
                            Text(current.provider.title)
                            Text(current.model)
                        }.font(.subheadline).foregroundStyle(KeyalaStyle.muted).multilineTextAlignment(.center)
                        if current.coupon == nil, current.billingVendor == .openRouter && current.provider != .openRouter {
                            Label("Billed through OpenRouter credits", systemImage: "arrow.triangle.branch").font(.subheadline).foregroundStyle(KeyalaStyle.teal)
                            if let model = current.upstreamModel { Text(model).font(.caption).textSelection(.enabled) }
                        }
                        StatusPill(status: current.status, isAgent: current.isAgent)
                        Text(current.status == "completed" ? current.actualCostMicrousd.map { String(format: "$%.6f", Double($0) / 1_000_000) } ?? "Not reported" : (current.isAgent && current.status == "uncertain" ? String(format: localized("%@ est."), displayedEstimate) : displayedEstimate))
                            .font(.system(size: priceSize, weight: .semibold)).monospacedDigit().minimumScaleFactor(0.6).lineLimit(1)
                        Text(current.status == "completed" ? "Cost from reported usage" : "Estimated cost")
                            .font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                    }.frame(maxWidth: .infinity).padding(.top, 12)
                    if current.isDemo { ModeBanner() }
                    if let coupon = current.coupon {
                        CouponDetails(coupon: coupon)
                    }
                    if current.isAgent, current.status != "pending", let key = current.keyLabel {
                        Card {
                            HStack(alignment: .top) {
                                Text("Key").foregroundStyle(KeyalaStyle.muted)
                                Spacer(minLength: 8)
                                VStack(alignment: .trailing, spacing: 4) {
                                    Text(key.name).foregroundStyle(KeyalaStyle.cream).multilineTextAlignment(.trailing)
                                    HStack(spacing: 6) {
                                        Text("••••\(key.last4)").monospacedDigit()
                                        if key.removed == true { Text("Removed").foregroundStyle(KeyalaStyle.warning) }
                                    }.font(.caption).foregroundStyle(KeyalaStyle.muted)
                                }
                            }.font(.subheadline)
                        }
                    }
                    ForEach(current.recordNotes, id: \.self) { note in
                        Text(note).font(.subheadline)
                    }
                    if current.status == "uncertain" {
                        Label(current.isAgent ? "Uncertain: final cost unknown. Not retried." : "The provider may have processed and charged for this request. It will not be retried automatically.", systemImage: "exclamationmark.triangle")
                            .font(.footnote).foregroundStyle(KeyalaStyle.warning)
                    }
                    if current.status == "sending" { ProgressView("Waiting for the provider…") }
                    Card {
                        VStack(alignment: .leading, spacing: 16) {
                            Text("What it sends").font(.headline)
                            if loadingDetail { ProgressView("Loading the complete request…") }
                            if current.payload == nil {
                                Text("The complete request must load before you can allow it.").font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                            } else {
                                ForEach(current.readableMessages) { message in
                                    VStack(alignment: .leading, spacing: 6) {
                                        Text(message.role).font(.caption.weight(.semibold)).foregroundStyle(KeyalaStyle.muted)
                                        Text(message.text).font(.body).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                }
                                if let payload = current.payload {
                                    if current.coupon != nil {
                                        Text("Full request").font(.headline)
                                        json(payload)
                                    } else {
                                        DisclosureGroup(isExpanded: $fullRequestExpanded) {
                                            json(payload)
                                        } label: {
                                            if current.isAgent {
                                                HStack { Text("Full request"); Spacer(); Text(String(format: localized("%@ chars"), payload.prettyPrinted.count.formatted())).foregroundStyle(KeyalaStyle.muted) }
                                            } else { Text("Full request") }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !current.isAgent {
                        Text("The estimate reserves an allowance; it is not a guarantee of the provider’s final charge.")
                            .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    }
                    if current.status == "pending" {
                        Card {
                            if current.coupon != nil {
                                Label("This call only", systemImage: "hand.raised")
                            } else {
                                Button { showPolicy = true } label: {
                                    HStack { Text("Allow").foregroundStyle(KeyalaStyle.muted); Spacer(); Text(LocalizedStringKey(accessTitle)); Image(systemName: "chevron.down").font(.caption) }
                                }.buttonStyle(.plain).disabled(deciding || !agentCanReview)
                            }
                        }

                    } else {
                        Button("Report a problem") { stay(); reporting = true }
                            .frame(minHeight: 44)
                            .sheet(isPresented: $reporting) {
                                NavigationStack { SupportReport(context: ReportContext(status: current.status, error: current.error, id: current.id)) }
                            }
                        if let response = current.response {
                            Card {
                                VStack(alignment: .leading, spacing: 12) {
                                    if let answer = current.xaiAnswer { Text(answer).textSelection(.enabled) }
                                    DisclosureGroup("Provider response", isExpanded: $responseExpanded) { json(response) }
                                }
                            }
                        } else if !loadingDetail {
                            Text(LocalizedStringKey(APIError.couponMessage(for: current.error) ?? current.error ?? "No provider response was recorded.")).font(.subheadline).foregroundStyle(KeyalaStyle.muted)
                        }
                    }
                }.padding(20)
            }.safeAreaInset(edge: .bottom) {
                if current.status == "pending" {
                    VStack(spacing: 8) {
                        decisionLayout {
                            Button(role: .destructive) { decide(approve: false) } label: { Text("Deny").lineLimit(1).frame(maxWidth: .infinity) }.buttonStyle(.bordered)
                            Button { decide(approve: true) } label: {
                                HStack { if deciding { ProgressView() }; Text("Allow").lineLimit(1); if requireDeviceAuthentication { Image(systemName: "lock.shield") } }.frame(maxWidth: .infinity)
                            }.buttonStyle(.borderedProminent).tint(KeyalaStyle.teal).foregroundStyle(KeyalaStyle.buttonText)
                                .disabled(loadingDetail || current.payload == nil || current.coupon.map { $0.status != .active } == true || !agentCanReview)
                        }.controlSize(.large).disabled(deciding)
                        if requireDeviceAuthentication { Text("Confirm with Face ID, Touch ID or your device passcode.").font(.footnote).foregroundStyle(KeyalaStyle.muted) }
                    }.padding(.horizontal, 20).padding(.vertical, 12).background(KeyalaStyle.navy)
                }
                if counting && remaining > 0 {
                    HStack {
                        Text(String(format: localized("Activity in %lld s"), Int64(remaining)))
                        Button("Stay here", action: stay).frame(minHeight: 44)
                    }.font(.footnote).padding(.horizontal).background(.regularMaterial)
                }
            }.background(KeyalaStyle.navy).localizedNavigationTitle("Review request").navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Done") { dismiss() } } }
                .sheet(isPresented: $showPolicy) {
                    ApprovalPolicyView(allowsTrust: current.allowsTrust, includesCurrentCall: true, agentMode: current.isAgent, canApply: agentCanReview, actionTitle: "Use this access", initialPolicy: access) { policy in
                        guard !current.isAgent || store.canReviewAgentRequest(current, at: .now) else { return }
                        access = policy
                        showPolicy = false
                    }.environment(\.dynamicTypeSize, dynamicTypeSize)
                }
                .onChange(of: current.allowsTrust) { _, allowed in if !allowed && access.mode == "trust" { access = .once } }
                .onChange(of: current.coupon?.id) { _, id in if id != nil { showPolicy = false } }
                .onChange(of: store.contextGeneration) { _, _ in dismiss() }
                .onAppear {
                    store.markOpened(request.id)
                    store.setActiveRequestReview(request.id)
                    if showAccessOnAppear {
#if DEBUG
                        if Bundle.main.bundleIdentifier == "app.keyala.kfadesignqa" {
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) {
                                guard current.status == "pending" else { return }
                                showPolicy = true
                            }
                        } else { showPolicy = true }
#else
                        showPolicy = true
#endif
                    }
                    if expandFullRequestOnAppear { fullRequestExpanded = true }
                    if current.isAgent { access = initialAccessPolicy }
                }
                .onDisappear {
                    decisionTask?.cancel()
                    if store.activeRequestReviewID == request.id { store.setActiveRequestReview(nil) }
                }
                .onReceive(Timer.publish(every: 1, on: .main, in: .common).autoconnect()) { policyCurrentDate = $0 }
                .task(id: "\(request.id):\(current.status)") { loadingDetail = true; await store.loadRequestDetails(id: current.id); loadingDetail = false }
                .refreshable { stay(); await store.loadRequestDetails(id: current.id) }
                .simultaneousGesture(DragGesture(minimumDistance: 3).onChanged { _ in stay() })
                .simultaneousGesture(LongPressGesture(minimumDuration: 0.3).onEnded { _ in stay() })
                .simultaneousGesture(TapGesture().onEnded { stay() })
                .onChange(of: fullRequestExpanded) { _, _ in stay() }
                .onChange(of: responseExpanded) { _, _ in stay() }
                .onChange(of: voiceOver) { _, enabled in if enabled { approvedHere = false } }
                .task(id: counting) {
                    remaining = 0
                    guard counting else { return }
                    for second in (1...15).reversed() {
                        remaining = second
                        do { try await Task.sleep(for: .seconds(1)) } catch { return }
                    }
                    if counting && !Task.isCancelled { returned(true) }
                }
        }.presentationDetents([.large])
    }
    private func json(_ value: JSONValue) -> some View {
        ScrollView(.horizontal) { Text(value.prettyPrinted).font(.system(.footnote, design: .monospaced)).textSelection(.enabled).padding(.vertical, 10) }
    }
    private func decide(approve: Bool) {
        guard !deciding else { return }
        deciding = true
        decisionTask = Task {
            defer { deciding = false }
            await store.decide(current, approve: approve, policy: approve ? access : .once, reviewed: true) { status in
                guard !Task.isCancelled else { return }
                if !approve && status == "denied" { returned(false) }
                if approve && !voiceOver { approvedHere = true }
            }
        }
    }
}

struct ApprovalPolicyView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var mode = "ask"
    @State private var count = 5
    @State private var budget = 1.0
    @State private var alert = 0.5
    var isApplying = false
    var allowsTrust = true
    var includesCurrentCall = false
    var agentMode = false
    var budgetTitle = "Total budget"
    var canApply = true
    var actionTitle = "Apply access"
    var initialPolicy = Policy.once
    var onApprove: (Policy) -> Void
    var body: some View {
        NavigationStack {
            Form {
                if agentMode {
                    Section {
                        agentOption("Once", selected: "ask")
                        agentOption("Next calls", selected: "count", subtitle: includesCurrentCall ? "Includes this call" : nil)
                        if mode == "count" {
                            HStack {
                                Text(String(format: localized("%d calls"), count))
                                Spacer()
                                Stepper("", value: $count,
                                        in: agentMode ? (includesCurrentCall ? 1...1_000_000 : 0...1_000_000) : 1...100)
                                    .labelsHidden()
                                    .accessibilityLabel(Text(String(format: localized("%d calls"), count)))
                            }.disabled(!canApply)
                        }
                        agentOption("Budget", selected: "budget", subtitle: includesCurrentCall ? "Includes this call" : nil)
                        if mode == "budget" {
                            HStack {
                                Text(LocalizedStringKey(agentMode && includesCurrentCall ? "Budget" : budgetTitle))
                                Spacer()
                                TextField("USD", value: $budget,
                                          format: .number.precision(.fractionLength(agentMode ? 2...6 : 2...2)))
                                    .keyboardType(.decimalPad).multilineTextAlignment(.trailing).frame(width: 100)
                                    .disabled(!canApply)
                            }
                        }
                    }
                } else {
                    Section("Approval scope") {
                        Picker("Allow", selection: $mode) { Text("Once").tag("ask"); Text("Next calls").tag("count"); Text("Budget").tag("budget"); if allowsTrust { Text("Trust this app").tag("trust") } }
                        if mode == "count" {
                            Stepper(agentMode ? "\(count) calls" : "\(count) requests", value: $count, in: 1...100)
                            if includesCurrentCall { Text("Next calls includes this call.").font(.footnote) }
                        }
                        if mode == "budget" { HStack { Text("Total budget"); Spacer(); TextField("USD", value: $budget, format: .number.precision(.fractionLength(2))).keyboardType(.decimalPad).multilineTextAlignment(.trailing).frame(width: 100) } }
                        if mode == "trust" { HStack { Text("Daily alert"); Spacer(); TextField("USD", value: $alert, format: .number.precision(.fractionLength(2))).keyboardType(.decimalPad).multilineTextAlignment(.trailing).frame(width: 100) } }
                    }
                    Section { Text("You can change or remove app access any time. Estimates are not guaranteed final charges.").font(.footnote).foregroundStyle(KeyalaStyle.muted) }
                    Section { applyButton }
                }
            }.safeAreaInset(edge: .bottom) {
                if agentMode { applyButton.padding(.horizontal, 16).padding(.vertical, 10).background(KeyalaStyle.navy) }
            }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle(agentMode ? "Access for this agent" : "Access for this app").navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                    if agentMode {
                        ToolbarItem(placement: .principal) {
                            Text("Access for this agent").font(.headline).multilineTextAlignment(.center).lineLimit(2).minimumScaleFactor(0.7)
                        }
                    }
                }
        }.presentationDetents(agentMode ? [.large] : [.medium, .large])
            .onAppear {
                mode = initialPolicy.mode
                count = initialPolicy.remainingCount ?? 5
                budget = initialPolicy.remainingUSD ?? 1.0
                alert = initialPolicy.alertUSDPerDay ?? 0.5
            }
    }

    private var applyButton: some View {
        Button { onApprove(Policy(mode: mode, remainingCount: mode == "count" ? count : nil, remainingUSD: mode == "budget" ? budget : nil, alertUSDPerDay: mode == "trust" ? alert : nil)) } label: { Text(LocalizedStringKey(actionTitle)) }
            .disabled(isApplying || !canApply || (mode == "trust" && !allowsTrust))
            .fontWeight(.semibold).frame(maxWidth: .infinity).buttonStyle(.borderedProminent)
            .tint(KeyalaStyle.teal).foregroundStyle(KeyalaStyle.buttonText)
            .controlSize(.large)
    }

    private func agentOption(_ title: LocalizedStringKey, selected value: String, subtitle: LocalizedStringKey? = nil) -> some View {
        Button { if canApply { mode = value } } label: {
            HStack(spacing: 12) {
                Image(systemName: mode == value ? "largecircle.fill.circle" : "circle")
                    .foregroundStyle(mode == value ? KeyalaStyle.teal : KeyalaStyle.muted)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).foregroundStyle(KeyalaStyle.cream)
                    if let subtitle { Text(subtitle).font(.caption).foregroundStyle(KeyalaStyle.muted) }
                }
                Spacer()
            }.frame(minHeight: 40).contentShape(Rectangle())
        }.buttonStyle(.plain).disabled(!canApply)
            .accessibilityElement(children: .combine)
            .accessibilityValue(mode == value ? Text("Selected") : Text("Not selected"))
    }
}

struct GrantsView: View {
    @EnvironmentObject private var store: AppStore
    @State private var selected: GrantRecord?
    @State private var showCoupons = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            R6PageTitle(title: "Apps")
            InfoBanner(areas: [.keys])
            if store.grants.isEmpty {
                ContentUnavailableView("No apps yet", systemImage: "square.grid.2x2")
                    .foregroundStyle(KeyalaStyle.muted)
                    .frame(maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(store.grants) { grant in
                            Button {
                                selected = grant
                            } label: {
                                CompactGrantRow(grant: grant, needsKey: grant.needsKey(in: store.keys))
                            }.buttonStyle(.plain)
                        }
                    }.padding(4).background(KeyalaStyle.panel, in: RoundedRectangle(cornerRadius: 18))
                }
            }
        }
        .padding(.horizontal, 20)
        .background(KeyalaStyle.navy.ignoresSafeArea())
        .modifier(R6PageSwipe(tab: 1))
        .modifier(R6FloatingMenu(actions: [
                R6Action(id: "coupons", title: "Coupons", systemImage: "ticket") { showCoupons = true },
                R6Action(id: "scan", title: "Scan QR code", systemImage: "qrcode.viewfinder") {
                    NotificationCenter.default.post(name: .keyalaConnectApp, object: ConnectEntry.scan)
                },
                R6Action(id: "manual", title: "Enter pairing code", systemImage: "keyboard") {
                    NotificationCenter.default.post(name: .keyalaConnectApp, object: ConnectEntry.manual)
                }
        ]))
        .toolbar(.hidden, for: .navigationBar)
        .navigationDestination(isPresented: $showCoupons) { CouponsView().toolbar(.visible, for: .navigationBar) }
        .sheet(item: $selected) { GrantDetailView(grant: $0) }
        .onChange(of: store.contextGeneration) { _, _ in selected = nil; showCoupons = false }
    }
}

private struct CompactGrantRow: View {
    let grant: GrantRecord
    let needsKey: Bool
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize

    var body: some View {
        if grant.isAgent {
            TimelineView(.periodic(from: .now, by: 1)) { context in row(at: context.date) }
        } else {
            row(at: .now)
        }
    }

    private func row(at date: Date) -> some View {
        HStack(spacing: 12) {
            avatar
            if dynamicTypeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 5) { identity(at: date); status(at: date) }
                Spacer(minLength: 0)
            } else {
                identity(at: date)
                Spacer(minLength: 6)
                status(at: date)
            }
        }
        .padding(.horizontal, 10).padding(.vertical, 8)
        .frame(minHeight: 44)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var avatar: some View {
        let colors = [Color(red: 0.23, green: 0.37, blue: 0.61),
                      Color(red: 0.17, green: 0.41, blue: 0.29),
                      Color(red: 0.52, green: 0.27, blue: 0.47)]
        let index = grant.id.utf8.reduce(0) { ($0 + Int($1)) % colors.count }
        if grant.isAgent { AgentTerminalTile(size: 38) }
        else {
            Text(grant.appName.first.map { String($0).uppercased() } ?? "?")
                .font(.headline).foregroundStyle(.white).lineLimit(1).minimumScaleFactor(0.6)
                .frame(width: 38, height: 38)
                .background(colors[index], in: RoundedRectangle(cornerRadius: 11))
                .accessibilityHidden(true)
        }
    }

    private func identity(at date: Date) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            if grant.isAgent { Text(grant.clientLabel?.isEmpty == false ? grant.clientLabel ?? grant.appName : grant.appName).font(.headline).foregroundStyle(KeyalaStyle.cream) }
            else { Text(grant.appName).font(.headline).foregroundStyle(KeyalaStyle.cream) }
            HStack(spacing: 4) {
                ProviderMark(provider: grant.provider, size: 16).accessibilityHidden(true)
                Text(grant.provider.title)
                if grant.billingVendor == .openRouter, grant.provider != .openRouter {
                    Text("via").accessibilityLabel("Billed through OpenRouter credits")
                    ProviderMark(provider: .openRouter, size: 16)
                }
            }
            .font(.caption).foregroundStyle(KeyalaStyle.muted)
            if grant.isAgent {
                HStack(spacing: 4) {
                    Image(systemName: "clock").accessibilityHidden(true)
                    if let expiry = AgentAccessRules.expiryDate(grant.expiresAt), expiry > date {
                        Text("Ends in \(expiry, style: .relative)")
                    } else { Text("Ended") }
                }.font(.caption).foregroundStyle(AgentAccessRules.isExpired(grant, at: date) ? KeyalaStyle.warning : KeyalaStyle.muted)
            }
        }
    }

    @ViewBuilder private func status(at date: Date) -> some View {
        if let coupon = grant.coupon {
            HStack(spacing: 4) {
                Image(systemName: "ticket").accessibilityHidden(true)
                if coupon.status == .active {
                    Text(coupon.remainingUSD, format: .currency(code: "USD").precision(.fractionLength(2...6)))
                        .accessibilityLabel(Text("Coupon credit remaining"))
                        .accessibilityValue(coupon.remainingUSD.formatted(.currency(code: "USD").precision(.fractionLength(2...6))))
                } else {
                    Text(LocalizedStringKey(coupon.status.title))
                }
            }
            .font(.caption.weight(.semibold))
            .padding(.horizontal, 8).padding(.vertical, 5)
            .foregroundStyle(coupon.status == .active ? Color.white : KeyalaStyle.muted)
            .background(coupon.status == .active ? CouponStyle.green : KeyalaStyle.muted.opacity(0.12), in: RoundedRectangle(cornerRadius: 7))
        } else if grant.isAgent && AgentAccessRules.isExpired(grant, at: date) {
            Text("Pair again").font(.caption.weight(.semibold)).foregroundStyle(KeyalaStyle.warning)
                .padding(.horizontal, 8).padding(.vertical, 5)
                .background(RoundedRectangle(cornerRadius: 7).strokeBorder(KeyalaStyle.warning.opacity(0.7)))
        } else if needsKey {
            Text("Needs key").font(.caption.weight(.semibold)).foregroundStyle(KeyalaStyle.warning)
                .padding(.horizontal, 8).padding(.vertical, 5)
                .background(RoundedRectangle(cornerRadius: 7).strokeBorder(KeyalaStyle.warning.opacity(0.7)))
        } else {
            HStack(spacing: 5) {
                Text(grant.spentUSD).font(.subheadline.bold()).monospacedDigit()
                    .accessibilityLabel(Text("Spent")).accessibilityValue(grant.spentUSD)
                Image(systemName: policy.symbol).font(.caption).foregroundStyle(KeyalaStyle.muted)
                    .accessibilityLabel(Text(policy.label))
            }
            .foregroundStyle(KeyalaStyle.cream)
        }
    }

    private var policy: (symbol: String, label: LocalizedStringKey) {
        if grant.trust { return ("checkmark.shield", "Trusted") }
        if grant.budgetMicrousd != nil { return ("dollarsign.circle", "Budget") }
        if grant.maxRequests != nil { return ("number.circle", "Count") }
        return ("hand.raised", "Ask each time")
    }
}

// Coupon surfaces follow the approved leaf-green ticket design in both appearances.
private enum CouponStyle {
    static let green = Color(red: 36 / 255, green: 94 / 255, blue: 62 / 255)
    static let ink = Color(red: 29 / 255, green: 43 / 255, blue: 34 / 255)
    static let muted = Color(red: 79 / 255, green: 95 / 255, blue: 84 / 255)
    static let paper = Color(red: 241 / 255, green: 245 / 255, blue: 238 / 255)
    static let line = Color(red: 226 / 255, green: 233 / 255, blue: 223 / 255)
}

private struct CouponDetails: View {
    let coupon: Coupon
    private var active: Bool { coupon.status == .active }
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .top, spacing: 12) { appName; Spacer(minLength: 8); status }
                VStack(alignment: .leading, spacing: 10) { appName; status }
            }
            VStack(alignment: .leading, spacing: 4) {
                Text("Remaining credit").font(.caption)
                // shortcut: recipient JSON has no original value, add progress when the contract supplies it.
                Text(coupon.remainingUSD, format: .currency(code: "USD").precision(.fractionLength(2...6)))
                    .font(.system(.largeTitle, design: .serif, weight: .bold)).monospacedDigit()
            }
            Label { Text("Only in \(coupon.app.name)") } icon: { Image(systemName: "lock.fill") }
                .font(.subheadline.weight(.medium))
            LabeledContent("Expires", value: coupon.expiresAt.asDate).font(.caption)
        }.foregroundStyle(active ? .white : CouponStyle.muted)
            .padding(20).frame(maxWidth: .infinity, alignment: .leading)
            .background(active ? CouponStyle.green : .white, in: RoundedRectangle(cornerRadius: 24))
            .overlay(RoundedRectangle(cornerRadius: 24).strokeBorder(CouponStyle.line, lineWidth: active ? 0 : 1))
    }
    private var appName: some View {
        HStack(alignment: .top, spacing: 10) {
            Text(String(coupon.app.name.prefix(1)).uppercased()).font(.headline)
                .foregroundStyle(CouponStyle.green).frame(width: 34, height: 34)
                .background(CouponStyle.paper, in: RoundedRectangle(cornerRadius: 10)).accessibilityHidden(true)
            Text(coupon.app.name).font(.headline).fixedSize(horizontal: false, vertical: true)
        }
    }
    private var status: some View {
        Text(LocalizedStringKey(coupon.status.title)).font(.caption.weight(.semibold))
            .foregroundStyle(CouponStyle.green).padding(.horizontal, 10).padding(.vertical, 5)
            .background(CouponStyle.paper, in: Capsule())
    }
}

private struct CouponsView: View {
    @EnvironmentObject private var store: AppStore
    @State private var coupons: [Coupon] = []
    @State private var error: String?
    @State private var loading = true

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if let error {
                    Text(error).foregroundStyle(KeyalaStyle.warning)
                    Button("Refresh") { Task { await load() } }.buttonStyle(.bordered)
                } else if loading && coupons.isEmpty {
                    ProgressView("Loading coupons…").frame(maxWidth: .infinity)
                } else if coupons.isEmpty {
                    ContentUnavailableView("No coupons claimed yet.", systemImage: "ticket",
                        description: Text("Scan a coupon QR or enter its code to claim one."))
                }
                ForEach(coupons) { coupon in
                    VStack(alignment: .leading, spacing: 10) {
                        CouponDetails(coupon: coupon)
                        VStack(alignment: .leading, spacing: 6) {
                            LabeledContent("Provider", value: coupon.vendor.title)
                            LabeledContent("Eligible models", value: coupon.models.joined(separator: ", "))
                        }.font(.caption).foregroundStyle(KeyalaStyle.muted).padding(.horizontal, 8)
                    }
                }
            }.padding(20)
        }.background(KeyalaStyle.navy).localizedNavigationTitle("Coupons")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button { NotificationCenter.default.post(name: .keyalaConnectApp, object: ConnectEntry.scan) } label: {
                        Label("Scan a coupon", systemImage: "qrcode.viewfinder")
                    }
                }
            }
            .task(id: store.contextGeneration) { coupons = []; await load() }
            .refreshable { await load() }
    }

    private func load() async {
        let generation = store.contextGeneration
        loading = true; error = nil
        defer { if generation == store.contextGeneration { loading = false } }
        do { coupons = try await store.coupons() }
        catch is CancellationError { }
        catch { if generation == store.contextGeneration && !Task.isCancelled { self.error = error.localizedDescription } }
    }
}

private struct CouponTicket: View {
    let preview: CouponPreview
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var flipped = false
    @State private var nudged = false
    @State private var nudge = 0.0
    @ScaledMetric(relativeTo: .largeTitle) private var amountSize = 60

    var body: some View {
        VStack(spacing: 0) {
            VStack(spacing: 10) {
                Text(String(preview.app.name.prefix(1)).uppercased())
                    .font(.title2.bold()).foregroundStyle(.white).frame(width: 52, height: 52)
                    .background(CouponStyle.green, in: RoundedRectangle(cornerRadius: 15)).accessibilityHidden(true)
                Text("Sponsored by \(preview.app.name)").font(.subheadline).foregroundStyle(CouponStyle.muted)
                Text(preview.perCouponUSD, format: .currency(code: "USD").precision(.fractionLength(2...6)))
                    .font(.system(size: amountSize, weight: .bold, design: .serif))
                    .minimumScaleFactor(0.6).lineLimit(1).foregroundStyle(CouponStyle.green)
                Text("Valid for \(preview.validityDays) days after claim").font(.subheadline).foregroundStyle(CouponStyle.muted)
                Label { Text("Only in \(preview.app.name)") } icon: { Image(systemName: "lock.fill") }
                    .font(.subheadline.weight(.semibold)).foregroundStyle(CouponStyle.green)
                    .padding(.horizontal, 12).padding(.vertical, 8).background(CouponStyle.paper, in: RoundedRectangle(cornerRadius: 14))
            }.multilineTextAlignment(.center).padding(24).frame(maxWidth: .infinity)
            Rectangle().fill(CouponStyle.line).frame(height: 1)
                .overlay {
                    GeometryReader { geometry in
                        Path { path in path.move(to: .zero); path.addLine(to: CGPoint(x: geometry.size.width, y: 0)) }
                            .stroke(.white, style: StrokeStyle(lineWidth: 2, dash: [5, 5]))
                    }
                }.padding(.horizontal, 20)
                .overlay {
                    HStack {
                        Circle().fill(KeyalaStyle.navy).frame(width: 24, height: 24).offset(x: -12)
                        Spacer()
                        Circle().fill(KeyalaStyle.navy).frame(width: 24, height: 24).offset(x: 12)
                    }
                }.accessibilityHidden(true)
            VStack(spacing: 16) {
                ZStack {
                    VStack(alignment: .leading, spacing: 12) {
                        LabeledContent("Eligible app") { Text("Only in \(preview.app.name)") }
                        LabeledContent("Provider", value: preview.vendor.title)
                        LabeledContent("Eligible models", value: preview.models.joined(separator: ", "))
                        LabeledContent("Claim by", value: preview.claimDeadline.asDate)
                    }.font(.subheadline).opacity(flipped ? 0 : 1)
                        .rotation3DEffect(.degrees(reduceMotion ? 0 : (flipped ? -180 : 0)), axis: (x: 0, y: 1, z: 0))
                        .accessibilityHidden(flipped)
                    VStack(alignment: .leading, spacing: 14) {
                        Text("How this coupon works").font(.headline)
                        step(1, title: "Only this app", detail: "Other apps cannot use this credit.")
                        step(2, title: "You approve every call", detail: "Review the full content and estimated cost before allowing it.")
                        step(3, title: "Stops when credit runs out", detail: "Used up or expired? Calls stop. Your own key is never used instead.")
                    }.opacity(flipped ? 1 : 0)
                        .rotation3DEffect(.degrees(reduceMotion ? 0 : (flipped ? 0 : 180)), axis: (x: 0, y: 1, z: 0))
                        .accessibilityHidden(!flipped)
                }
                Button { flipped.toggle(); nudge = 0 } label: {
                    Label {
                        Text(LocalizedStringKey(flipped ? "Back to coupon details" : "Flip to see how it works"))
                    } icon: { Image(systemName: "arrow.triangle.2.circlepath") }
                        .font(.subheadline.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44)
                        .padding(.horizontal, 8)
                }.buttonStyle(.plain).foregroundStyle(CouponStyle.green)
                    .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(CouponStyle.green, style: StrokeStyle(lineWidth: 1, dash: [5, 4])))
                    .accessibilityIdentifier("coupon.flip")
            }.padding(24)
                .rotation3DEffect(.degrees(reduceMotion ? 0 : nudge), axis: (x: 1, y: 0, z: 0), anchor: .top)
                .animation(reduceMotion ? nil : .easeInOut(duration: 0.45), value: flipped)
        }.foregroundStyle(CouponStyle.ink).background(.white, in: RoundedRectangle(cornerRadius: 26))
            .overlay(RoundedRectangle(cornerRadius: 26).strokeBorder(CouponStyle.line, lineWidth: 1))
            .task {
                guard !nudged else { return }
                nudged = true
                guard !reduceMotion else { return }
                do {
                    try await Task.sleep(for: .seconds(1.2))
                    guard !reduceMotion, !flipped else { return }
                    withAnimation(.easeOut(duration: 0.22)) { nudge = -12 }
                    try await Task.sleep(for: .seconds(0.22))
                    withAnimation(.easeOut(duration: 0.35)) { nudge = 0 }
                } catch { nudge = 0 }
            }
            .onChange(of: reduceMotion) { _, _ in nudge = 0 }
    }

    private func step(_ number: Int, title: LocalizedStringKey, detail: LocalizedStringKey) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text(number, format: .number).font(.caption.bold()).foregroundStyle(CouponStyle.green)
                .frame(width: 26, height: 26).background(CouponStyle.paper, in: Circle()).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.subheadline.bold())
                Text(detail).font(.footnote).foregroundStyle(CouponStyle.muted)
            }.fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct CouponOfferDetails: View {
    let preview: CouponPreview
    var body: some View {
        LabeledContent("Sponsor", value: preview.app.name)
        LabeledContent("Provider", value: preview.vendor.title)
        LabeledContent("Eligible models", value: preview.models.joined(separator: ", "))
        LabeledContent("Coupon value") {
            Text(preview.perCouponUSD, format: .currency(code: "USD").precision(.fractionLength(2...6)))
        }
        LabeledContent("Claim by", value: preview.claimDeadline.asDate)
        LabeledContent("Valid after claim") { Text("\(preview.validityDays) days") }
    }
}

struct CouponClaimView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    let code: String
    @State private var preview: CouponPreview?
    @State private var claimed: Coupon?
    @State private var error: String?
    @State private var reload = 0
    @State private var claimTask: Task<Void, Never>?
    @State private var claiming = false

    var body: some View {
        Group {
            if store.account == nil {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Sign in to review this coupon").font(.headline)
                    Text("Your coupon link will stay here while you sign in.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    AccountView()
                }.padding(.top)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 20) {
                        if let coupon = claimed ?? preview?.coupon {
                            Label("Coupon claimed", systemImage: "checkmark.circle.fill")
                                .font(.headline).foregroundStyle(KeyalaStyle.teal)
                            CouponDetails(coupon: coupon)
                            LabeledContent("Provider", value: coupon.vendor.title)
                            LabeledContent("Eligible models", value: coupon.models.joined(separator: ", "))
                        } else if let preview {
                            CouponTicket(preview: preview)
                            if preview.claimable {
                                Button { claim(preview) } label: {
                                    Text("Claim coupon").font(.headline).foregroundStyle(.white)
                                        .frame(maxWidth: .infinity, minHeight: 54)
                                        .background(CouponStyle.green, in: Capsule())
                                }.buttonStyle(.plain).disabled(claiming)
                                    .accessibilityIdentifier("coupon.claim")
                            } else {
                                Label("This coupon is no longer available to claim.", systemImage: "exclamationmark.circle")
                                    .foregroundStyle(KeyalaStyle.warning)
                            }
                        } else if error == nil {
                            ProgressView("Loading coupon…").frame(maxWidth: .infinity)
                        }
                        if claiming { ProgressView().frame(maxWidth: .infinity) }
                        if let error {
                            Text(error).foregroundStyle(KeyalaStyle.warning)
                            Button("Refresh") { reload += 1 }.buttonStyle(.bordered).disabled(claiming)
                        }
                        Text("Connect to this app separately to use its coupon. You still approve every call.")
                            .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                        LabeledContent("Keyala server", value: store.serverHost)
                            .font(.caption).foregroundStyle(KeyalaStyle.muted)
                    }.padding(20)
                }
            }
        }.background(KeyalaStyle.navy).localizedNavigationTitle("Coupon")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") {
                        if store.pendingCouponCode == code { store.pendingCouponCode = nil }
                        dismiss()
                    }.disabled(claiming)
                }
            }
            .interactiveDismissDisabled(claiming)
            .task(id: "\(store.contextGeneration):\(store.linkGeneration):\(store.account?.id ?? ""):\(reload)") { await load() }
            .onDisappear { claimTask?.cancel() }
    }

    private func load() async {
        claimTask?.cancel(); claiming = false; preview = nil; claimed = nil; error = nil
        guard store.account != nil else { return }
        do { preview = try await store.couponPreview(code: code) }
        catch is CancellationError { }
        catch { if !Task.isCancelled { self.error = error.localizedDescription } }
    }

    private func claim(_ preview: CouponPreview) {
        guard !claiming else { return }
        claiming = true; error = nil
        claimTask = Task {
            defer { if !Task.isCancelled { claiming = false } }
            do { claimed = try await store.claimCoupon(code: code, preview: preview) }
            catch is CancellationError { }
            catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }
}

struct AgentIdentity: View {
    let clientLabel: String?
    var centered = false
    var body: some View {
        VStack(alignment: centered ? .center : .leading, spacing: 6) {
            Text("Local agent").font(.headline).foregroundStyle(KeyalaStyle.teal)
                .padding(.horizontal, 9).padding(.vertical, 5)
                .background(KeyalaStyle.teal.opacity(0.12), in: Capsule())
            if let clientLabel, !clientLabel.isEmpty {
                Text(clientLabel).font(.headline).foregroundStyle(KeyalaStyle.cream).multilineTextAlignment(centered ? .center : .leading).textSelection(.enabled)
                Text("self-reported").font(.caption2.weight(.medium)).foregroundStyle(KeyalaStyle.muted)
                    .padding(.horizontal, 6).padding(.vertical, 2)
                    .overlay(Capsule().strokeBorder(KeyalaStyle.muted.opacity(0.5)))
            }
        }.frame(maxWidth: .infinity, alignment: centered ? .center : .leading)
            .accessibilityElement(children: .combine)
    }
}

struct AgentConnectionEnd: View {
    let expiresAt: String
    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { context in
            let formatter = ISO8601DateFormatter()
            let plain = formatter.date(from: expiresAt)
            let _ = formatter.formatOptions.insert(.withFractionalSeconds)
            if let end = plain ?? formatter.date(from: expiresAt) {
                if end <= context.date { Text("Ended") }
                else { Text("Ends in \(end, style: .relative)") }
            } else { Text("Ended") }
        }
    }
}

struct GrantCard: View {
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    private var metricLayout: AnyLayout {
        dynamicTypeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 14)) : AnyLayout(HStackLayout(spacing: 14))
    }
    let grant: GrantRecord
    var body: some View {
        Card { VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                if grant.isAgent { AgentTerminalTile(size: 38) }
                VStack(alignment: .leading, spacing: 4) {
                    if grant.isAgent { AgentIdentity(clientLabel: grant.clientLabel, centered: true) }
                    else { Text(grant.appName).font(.headline).foregroundStyle(KeyalaStyle.cream) }
                    Text(grant.model.isEmpty ? grant.provider.title : "\(grant.provider.title)  /  \(grant.model)")
                        .font(.caption).foregroundStyle(KeyalaStyle.muted)
                }
                Spacer()
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(KeyalaStyle.muted)
            }
            if let coupon = grant.coupon {
                CouponDetails(coupon: coupon)
            } else {
                metricLayout {
                    metric("REQUESTS", value: grant.maxRequests.map { "\($0) left" } ?? "\(grant.usedRequests) used")
                    if !dynamicTypeSize.isAccessibilitySize { Rectangle().fill(.white.opacity(0.1)).frame(width: 1, height: 32) }
                    metric("SPENT", value: grant.spentUSD)
                    if !dynamicTypeSize.isAccessibilitySize { Rectangle().fill(.white.opacity(0.1)).frame(width: 1, height: 32) }
                    metric("POLICY", value: grant.trust ? "Trusted" : (grant.budgetMicrousd != nil ? "Budget" : (grant.maxRequests != nil ? "Count" : "Ask each time")))
                }
                if let remaining = grant.budgetMicrousd { Text(String(format: "$%.2f remaining", Double(remaining) / 1_000_000)).font(.caption).foregroundStyle(KeyalaStyle.teal) }
                if grant.isAgent { AgentConnectionEnd(expiresAt: grant.expiresAt).font(.caption).foregroundStyle(KeyalaStyle.muted) }
                else { Text(grant.expiresAt.isEmpty ? "No expiry" : "Expires \(grant.expiresAt.asDate)").font(.caption).foregroundStyle(KeyalaStyle.muted) }
            }
        } }
    }
    func metric(_ name: String, value: String) -> some View { VStack(alignment: .leading, spacing: 4) { Text(name).font(.caption2.bold()).tracking(0.8).foregroundStyle(KeyalaStyle.muted); Text(value).font(.subheadline.weight(.semibold)).foregroundStyle(KeyalaStyle.cream) }.frame(maxWidth: .infinity, alignment: .leading) }
}

struct GrantDetailView: View {
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var now = Date.now
    @State private var contextGenerationAtOpen = 0
    @State private var showPolicy = false
    @State private var showRebind = false
    @State private var rebindKeyID: String?
    @State private var rebindError: String?
    @State private var confirmDisconnect = false
    @State private var copiedCommand = false
    @State private var updating = false
    let grant: GrantRecord
    var showAccessOnAppear = false
    private var current: GrantRecord { store.grants.first(where: { $0.id == grant.id }) ?? grant }
    private var agentCanEdit: Bool {
        guard let latest = store.grants.first(where: { $0.id == current.id }) else { return false }
        return contextGenerationAtOpen == store.contextGeneration && AgentAccessRules.canChangeAccess(latest, at: now)
    }
    private var agentExpired: Bool { current.isAgent && !agentCanEdit }
    private var pairCommand: String? { AgentAccessRules.pairCommand(for: current) }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    if current.isAgent { agentPanel }
                    else {
                        GrantCard(grant: current)
                        if current.coupon == nil, current.billingVendor == .openRouter && current.provider != .openRouter {
                            Label("Billed through OpenRouter credits", systemImage: "arrow.triangle.branch").foregroundStyle(KeyalaStyle.teal)
                        }
                        InfoBanner()
                        if current.coupon == nil {
                            let choices = store.keys.filter { $0.provider == (current.billingVendor ?? current.provider) }
                            if let key = choices.first(where: { $0.id == current.keyID }) {
                                LabeledContent("Key for this app", value: key.selectionTitle)
                            } else {
                                Label("This app needs a key", systemImage: "exclamationmark.triangle").foregroundStyle(KeyalaStyle.warning)
                            }
                            Button("Change key") {
                                rebindError = nil
                                rebindKeyID = current.keyID
                                showRebind = true
                            }.disabled(updating || store.demoMode || !choices.contains(where: { $0.id != current.keyID }))
                            Button { showPolicy = true } label: { Label("Change policy", systemImage: "slider.horizontal.3").frame(maxWidth: .infinity).padding(14).background(.white.opacity(0.08), in: Capsule()) }.disabled(updating)
                        } else {
                            Text("Coupon calls must be approved one at a time.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                        }
                    }
                    if let blocked = current.blockedCalls {
                        Card {
                            VStack(alignment: .leading, spacing: 8) {
                                LabeledContent("Blocked in the last 30 days", value: blocked.total.formatted()).font(.headline)
                                let since = AgentAccessRules.expiryDate(blocked.since)?.formatted(date: .abbreviated, time: .shortened) ?? blocked.since
                                Text(String(format: localized("Counting since %@"), since)).font(.footnote)
                                ForEach(blocked.byReason.sorted { $0.key < $1.key }, id: \.key) { entry in
                                    LabeledContent(GrantRecord.BlockedCalls.label(for: entry.key), value: entry.value.formatted())
                                }
                            }
                        }
                    }
                    if updating { ProgressView() }
                }.padding(20)
            }.safeAreaInset(edge: .bottom) {
                if current.isAgent {
                    Button(role: .destructive) { confirmDisconnect = true } label: {
                        Text(agentExpired ? "Remove from list" : "Disconnect")
                            .frame(maxWidth: .infinity).padding(14)
                            .background(.white.opacity(0.08), in: Capsule())
                    }.disabled(updating).padding(.horizontal, 20).padding(.vertical, 10).background(KeyalaStyle.navy)
                } else {
                    Button(role: .destructive) { confirmDisconnect = true } label: { Label("Disconnect app", systemImage: "hand.raised.slash").frame(maxWidth: .infinity).padding(14).background(Color.red.opacity(0.16), in: Capsule()) }.disabled(updating).padding(.horizontal, 20).padding(.vertical, 10).background(KeyalaStyle.navy)
                }
            }.background(KeyalaStyle.navy.ignoresSafeArea()).localizedNavigationTitle(grant.appName).navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Done") { dismiss() } } }
                .confirmationDialog("Disconnect this app?", isPresented: $confirmDisconnect, titleVisibility: .visible) {
                    Button(current.isAgent ? (agentExpired ? "Remove from list" : "Disconnect") : "Disconnect app", role: .destructive) {
                        updating = true
                        Task { defer { updating = false }; if await store.revoke(grant) { dismiss() } }
                    }
                } message: {
                    Text(current.coupon == nil ? "This app loses permission to use its bound key. Your stored key and past history stay. Requests already sent may still finish." : "This app loses access. Your coupon and past requests remain in Keyala.")
                }
                .sheet(isPresented: $showRebind) {
                    NavigationStack {
                        Form {
                            Picker("Key for this app", selection: $rebindKeyID) {
                                Text("Choose a key").tag(nil as String?)
                                ForEach(store.keys.filter { $0.provider == (current.billingVendor ?? current.provider) }) { key in
                                    Text(key.selectionTitle).tag(Optional(key.id))
                                }
                            }.disabled(updating)
                            Text("Future requests use the selected key under this app’s existing policy.")
                                .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                            if let rebindError { Text(rebindError).foregroundStyle(KeyalaStyle.warning) }
                        }
                        .localizedNavigationTitle("Change key").navigationBarTitleDisplayMode(.inline)
                        .toolbar {
                            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { showRebind = false }.disabled(updating) }
                            ToolbarItem(placement: .confirmationAction) {
                                Button("Apply") { rebind() }.disabled(updating || rebindKeyID == nil || rebindKeyID == current.keyID)
                            }
                        }
                        .interactiveDismissDisabled(updating)
                    }
                }
                .sheet(isPresented: $showPolicy) {
                    ApprovalPolicyView(isApplying: updating, allowsTrust: !current.isAgent, agentMode: current.isAgent, budgetTitle: current.isAgent ? "Future calls" : "Total budget", canApply: !current.isAgent || agentCanEdit, initialPolicy: current.accessPolicy) { policy in
                        guard !current.isAgent || (contextGenerationAtOpen == store.contextGeneration &&
                            store.grants.first(where: { $0.id == current.id }).map { AgentAccessRules.canChangeAccess($0, at: .now) } == true) else { return }
                        guard !updating else { return }
                        updating = true
                        Task { defer { updating = false }; if await store.update(grant, policy: policy, expectedGeneration: contextGenerationAtOpen) { showPolicy = false } }
                    }.environment(\.dynamicTypeSize, dynamicTypeSize)
                }
                .onChange(of: current.isAgent) { _, agent in if agent { showRebind = false } }
                .onReceive(Timer.publish(every: 1, on: .main, in: .common).autoconnect()) { now = $0 }
                .onAppear { contextGenerationAtOpen = store.contextGeneration }
                .onAppear {
                    guard showAccessOnAppear && !agentExpired else { return }
#if DEBUG
                    if Bundle.main.bundleIdentifier == "app.keyala.kfadesignqa" {
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) {
                            guard !agentExpired,
                                  store.grants.contains(where: { $0.id == current.id }) else { return }
                            showPolicy = true
                        }
                    } else { showPolicy = true }
#else
                    showPolicy = true
#endif
                }
                .onChange(of: store.grants.map(\.id)) { _, ids in if !ids.contains(current.id) { dismiss() } }
                .onChange(of: store.contextGeneration) { _, _ in dismiss() }
        }
    }

    @ViewBuilder private var agentPanel: some View {
        VStack(spacing: 18) {
            VStack(spacing: 8) {
                AgentTerminalTile()
                AgentIdentity(clientLabel: current.clientLabel, centered: true)
                HStack(spacing: 5) {
                    Image(systemName: "clock").accessibilityHidden(true)
                    AgentConnectionEnd(expiresAt: current.expiresAt)
                }.font(.subheadline).foregroundStyle(agentExpired ? KeyalaStyle.warning : KeyalaStyle.muted)
            }.frame(maxWidth: .infinity)
            Card {
                VStack(spacing: 0) {
                    agentRow("Provider") {
                        ProviderMark(provider: current.provider, size: 18).accessibilityHidden(true)
                        Text(current.provider.rawValue == "gemini" ? "Google Gemini" : current.provider.title)
                    }
                    Divider().overlay(KeyalaStyle.line)
                    agentRow("Key") {
                        let label = current.keyLabel
                        if let label { Text("\(label.name)  ••••\(label.last4)") }
                        else { Text("Removed key") }
                        Image(systemName: "lock.fill").font(.caption).accessibilityLabel("Locked key")
                    }
                    Divider().overlay(KeyalaStyle.line)
                    Button { if !agentExpired { showPolicy = true } } label: {
                        agentRow("Access") {
                            Text(agentExpired ? "—" : accessSummary(current))
                            if !agentExpired { Image(systemName: "chevron.right").font(.caption) }
                        }
                    }.buttonStyle(.plain).disabled(agentExpired || updating)
                    Divider().overlay(KeyalaStyle.line)
                    agentRow("Spent") { Text(current.spentUSD + ", " + String(format: localized("%d calls"), current.usedRequests)) }
                }
            }
            if agentExpired {
                Card {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("Pair again").font(.headline)
                        Button {
                            guard let pairCommand else { return }
                            UIPasteboard.general.string = pairCommand
                            copiedCommand = true
                            store.showSuccess("Command copied.")
                        } label: {
                            HStack { Text(pairCommand ?? "").font(.system(.footnote, design: .monospaced)).lineLimit(2).textSelection(.enabled); Spacer(); Image(systemName: copiedCommand ? "checkmark" : "doc.on.doc").accessibilityLabel("Copy command") }
                        }.buttonStyle(.plain).accessibilityLabel("Copy pair again command").disabled(pairCommand == nil)
                    }
                }
            }
        }
    }

    private func agentRow<Content: View>(_ title: LocalizedStringKey, @ViewBuilder value: () -> Content) -> some View {
        HStack {
            Text(title).foregroundStyle(KeyalaStyle.muted)
            Spacer(minLength: 8)
            value().foregroundStyle(KeyalaStyle.cream)
        }.font(.subheadline).frame(minHeight: 48)
    }

    private func accessSummary(_ grant: GrantRecord) -> String {
        if let count = grant.maxRequests { return String(format: localized("Next calls, %d left"), count) }
        if let budget = grant.budgetMicrousd { return String(format: localized("Budget, $%.2f"), Double(budget) / 1_000_000) }
        return localized("Ask each time")
    }

    private func rebind() {
        guard !updating, let keyID = rebindKeyID, keyID != current.keyID else { return }
        let generation = store.contextGeneration
        let grant = current
        updating = true
        rebindError = nil
        Task {
            defer { updating = false }
            do {
                try await store.rebindGrant(grant, keyID: keyID)
                if generation == store.contextGeneration { showRebind = false }
            } catch {
                if generation == store.contextGeneration { rebindError = error.localizedDescription }
            }
        }
    }
}

struct AccountView: View {
    @EnvironmentObject private var store: AppStore
    @State private var stagingUsername = ""
    @State private var stagingPassword = ""
    @State private var confirmStop = false
    @State private var confirmSessions = false
    @State private var confirmSignOut = false

    var body: some View {
        Form {
            Section {
                PageHeader(eyebrow: "Keyala", title: "Account", subtitle: "Manage your sign-in.")
                InfoBanner()
            }.listRowBackground(KeyalaStyle.navy)
            Section("Profile") {
                if store.demoMode {
                    Label("Sample data", systemImage: "person.crop.circle")
                    Text("Turn off sample data in Developer options to sign in.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                } else if let account = store.account {
                    if let email = account.displayEmail {
                        LabeledContent("Email", value: email)
                    }
                    LabeledContent("Account ID", value: account.id)
                    LabeledContent("Server", value: store.serverURL)
                    if account.authProvider == "google" {
                        Text("Google manages your sign-in identity. This Keyala account is independent of Sign in with Apple.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    }
                    if account.authProvider == "apple" {
                        Text("Apple manages your sign-in identity. Change your email or Apple Account settings with Apple. You can set a separate web password in Account > Web password.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    }
                    Button("Sign out on this iPhone") { confirmSignOut = true }.disabled(store.busy)
                } else {
                    AccountAuthenticationButtons(mode: .signIn)
                    Text("New here? Continuing creates your Keyala account. Returning users sign in to the same account.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                }
            }
            if !store.demoMode, store.account != nil {
                Section("Security & access") {
                    NavigationLink("Web password") { WebPasswordView() }
                    NavigationLink("Sign in on the web") { WebSignInHelpView() }
                    if store.authenticationMethods?.passkeys == true { NavigationLink("Passkeys") { PasskeysView() } }
                    Button("Sign out other devices") { confirmSessions = true }.disabled(store.busy)
                    Button("Stop all app permissions", role: .destructive) { confirmStop = true }.disabled(store.busy)
                    Text("Signing out devices does not revoke app permissions. Stop permissions separately if an app or token may be compromised.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                }
                Section("Delete account") {
                    NavigationLink("Delete Keyala account") { DeleteAccountView() }.disabled(store.busy)
                    Text("Permanently remove your Keyala account, keys, permissions and history. Your provider accounts and subscriptions are separate.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                }
            }
            if !store.demoMode, store.account == nil, store.supportsPasswordSignIn {
                Section("Password sign-in") {
                    TextField("Username", text: $stagingUsername)
                        .textContentType(.username).textInputAutocapitalization(.never).autocorrectionDisabled()
                    SecureField("Password", text: $stagingPassword)
                        .textContentType(.password)
                    Button("Sign in with password") {
                        let username = stagingUsername.trimmingCharacters(in: .whitespacesAndNewlines)
                        let password = stagingPassword
                        stagingPassword = ""
                        Task { await store.signInPassword(username: username, password: password) }
                    }.disabled(store.busy || stagingUsername.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || stagingPassword.isEmpty)
                }
            }
            if store.developerOptions, !store.demoMode, store.account == nil, !store.supportsPasswordSignIn, store.serverURL != AppPreferences.productionURL {
                Section("Development sign-in") {
                    TextField("Developer email", text: $store.email)
                        .keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled()
                    Button("Sign in to development server") {
                        Task { store.saveSettings(); await store.signIn() }
                    }.disabled(store.busy)
                    Text("Available when the server enables development login.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                }
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy.ignoresSafeArea()).navigationBarTitleDisplayMode(.inline)
        .task(id: store.serverURL) { await store.loadAuthenticationMethods() }
        .confirmationDialog("Sign out on this iPhone?", isPresented: $confirmSignOut, titleVisibility: .visible) {
            Button("Sign out", role: .destructive) { Task { await store.signOutRemotely() } }
        } message: { Text("This ends this device’s server session. Other devices and app permissions stay active.") }
        .confirmationDialog("Sign out other devices?", isPresented: $confirmSessions, titleVisibility: .visible) {
            Button("Sign out other devices", role: .destructive) { Task { await store.revokeOtherSessions() } }
        } message: { Text("This iPhone stays signed in. App permissions stay active until you stop them separately.") }
        .confirmationDialog("Stop all app permissions?", isPresented: $confirmStop, titleVisibility: .visible) {
            Button("Stop permissions", role: .destructive) { Task { await store.stopAllPermissions() } }
        } message: { Text("Every connected app will lose access. Unsent requests are denied. Already-sent requests may still finish; your keys stay stored.") }

    }
}

struct GoogleAuthenticationButton: View {
    @Environment(\.isEnabled) private var isEnabled
    var title: LocalizedStringKey = "Continue with Google"
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image("GoogleMark").renderingMode(.original).resizable().scaledToFit()
                    .frame(width: 22, height: 22)
                    .frame(width: 42, height: 42)
                    .background(.white, in: RoundedRectangle(cornerRadius: 3))
                    .accessibilityHidden(true)
                Text(title).font(.system(.body, design: .default, weight: .medium))
                    .foregroundStyle(.white).frame(maxWidth: .infinity)
                    .padding(.trailing, 42)
            }
            .padding(2).frame(maxWidth: .infinity, minHeight: 46)
            .background(Color(red: 66 / 255, green: 133 / 255, blue: 244 / 255), in: RoundedRectangle(cornerRadius: 5))
            .contentShape(RoundedRectangle(cornerRadius: 5))
        }.buttonStyle(.plain).opacity(isEnabled ? 1 : 0.55)
    }
}

struct AccountAuthenticationButtons: View {
    @EnvironmentObject private var store: AppStore
    let mode: SignInWithAppleButton.Label
    var body: some View {
        VStack(spacing: 12) {
            AppleAuthenticationButton(mode: mode)
            if store.authenticationMethods?.google == true {
                GoogleAuthenticationButton { Task { await store.signInGoogle() } }.disabled(store.busy)
                Text("Google creates a separate Keyala account. No Apple account is required.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
            if store.authenticationMethods?.passkeys == true {
                Button { Task { await store.signInPasskey() } } label: { Label("Sign in with a passkey", systemImage: "person.badge.key") }
                    .frame(maxWidth: .infinity, minHeight: 46).buttonStyle(.bordered).disabled(store.busy)
            }
            if store.busy { ProgressView("Verifying account…") }
        }.task(id: store.serverURL) { await store.loadAuthenticationMethods() }
    }
}

struct PasskeysView: View {
    @EnvironmentObject private var store: AppStore
    @State private var removing: PasskeyRecord?
    @State private var adding = false
    var body: some View {
        Form {
            Section {
                Text("Passkeys sign in to this Keyala account with your device or credential manager. They do not require an Apple sign-in account.")
                Text("Create a passkey after signing in. To use another device, use your credential manager’s sync or the system’s nearby-device option.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                LabeledContent("Server", value: store.serverURL)
                Button("Add a passkey") { adding = true }.disabled(store.busy)
            }
            Section("Registered passkeys") {
                if store.passkeys.isEmpty { Text("No passkeys registered.").foregroundStyle(KeyalaStyle.muted) }
                ForEach(store.passkeys) { passkey in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(passkey.name.isEmpty ? localized("Passkey") : passkey.name)
                        Text(passkey.createdAt.asDate).font(.caption).foregroundStyle(KeyalaStyle.muted)
                        Button("Remove passkey", role: .destructive) { removing = passkey }.disabled(store.busy)
                    }
                }
            }
            Section {
                Text("Removing a passkey disables it on this server. Your credential manager may keep its saved copy; remove that copy there if needed.").font(.footnote)
                InfoBanner()
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Passkeys")
            .sheet(isPresented: $adding) { NavigationStack { PasskeyEnrollmentVerificationView() } }
            .task(id: store.contextGeneration) { await store.loadPasskeys() }
            .confirmationDialog("Remove this passkey?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), titleVisibility: .visible) {
                if let passkey = removing { Button("Remove passkey", role: .destructive) { removing = nil; Task { await store.removePasskey(id: passkey.id) } } }
            } message: { Text("You will need another passkey or your original sign-in provider to sign in again.") }
    }
}

struct PasskeyEnrollmentVerificationView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @State private var password = ""
    @State private var generation: Int?
    var body: some View {
        Form {
            Section {
                Text("Verify your identity before adding a passkey.")
                if store.account?.authProvider == "apple" {
                    SignInWithAppleButton(.continue, onRequest: { request in
                        generation = store.contextGeneration; request.requestedScopes = []
                    }, onCompletion: verifyApple)
                        .signInWithAppleButtonStyle(colorScheme == .dark ? .white : .black).frame(height: 46).disabled(store.busy)
                } else if store.account?.authProvider == "google", store.authenticationMethods?.google == true {
                    GoogleAuthenticationButton { Task { if await store.addPasskeyWithGoogle() { dismiss() } } }.disabled(store.busy)
                } else if store.account?.authProvider == "password" {
                    SecureField("Account password", text: $password).textContentType(.password)
                    Button("Verify and add passkey") {
                        let value = password; password = ""
                        Task { if await store.addPasskey(proof: FreshIdentity(password: value)) { dismiss() } }
                    }.disabled(store.busy || password.isEmpty)
                } else if store.account?.authProvider == "dev", store.developerOptions {
                    Button("Verify and add passkey") { Task { if await store.addPasskey(proof: FreshIdentity(email: store.account?.email)) { dismiss() } } }.disabled(store.busy)
                }
                if !store.passkeys.isEmpty {
                    Button("Verify with an existing passkey") { Task { if await store.addPasskeyWithExistingPasskey() { dismiss() } } }.disabled(store.busy)
                }
                if store.busy { ProgressView("Verifying account…") }
                InfoBanner()
            }
        }.localizedNavigationTitle("Add a passkey")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.disabled(store.busy) } }
            .onChange(of: store.contextGeneration) { _, _ in dismiss() }
            .interactiveDismissDisabled(store.busy)
    }
    private func verifyApple(_ result: Result<ASAuthorization, Error>) {
        do {
            let authorization = try result.get()
            guard generation == store.contextGeneration else { return }
            generation = nil
            guard let credential = authorization.credential as? ASAuthorizationAppleIDCredential,
                  let token = credential.identityToken.flatMap({ String(data: $0, encoding: .utf8) }) else { throw APIError.invalidResponse }
            Task { if await store.addPasskey(proof: FreshIdentity(idToken: token)) { dismiss() } }
        } catch {
            if (error as? ASAuthorizationError)?.code == .canceled { return }
            store.errorMessage = error.localizedDescription; store.showError = true
        }
    }
}

struct AppleAuthenticationButton: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.colorScheme) private var colorScheme
    let mode: SignInWithAppleButton.Label

    var body: some View {
        SignInWithAppleButton(mode, onRequest: { $0.requestedScopes = [.email] }, onCompletion: handleAppleSignIn)
            .signInWithAppleButtonStyle(colorScheme == .dark ? .white : .black)
            .frame(height: 46)
            .disabled(store.busy)
    }

    private func handleAppleSignIn(_ result: Result<ASAuthorization, Error>) {
        do {
            let authorization = try result.get()
            guard let credential = authorization.credential as? ASAuthorizationAppleIDCredential,
                  let tokenData = credential.identityToken,
                  let idToken = String(data: tokenData, encoding: .utf8) else {
                store.errorMessage = "Apple did not return an identity token."
                store.showError = true
                return
            }
            Task { await store.signInApple(idToken: idToken) }
        } catch {
            if (error as? ASAuthorizationError)?.code == .canceled { return }
            store.errorMessage = error.localizedDescription
            store.showError = true
        }
    }
}

struct WelcomeView: View {
    @EnvironmentObject private var store: AppStore
    var body: some View {
        ScrollView { VStack(alignment: .leading, spacing: 28) {
            Image("BrandMark").resizable().scaledToFit().frame(width: 88, height: 88).clipShape(RoundedRectangle(cornerRadius: 22)).accessibilityHidden(true).padding(.top, 28)
            PageHeader(eyebrow: "Keyala", title: "Your keys.\nYour permission.", subtitle: "Use AI apps with your own provider account. Review what each app sends before it runs.")
            VStack(alignment: .leading, spacing: 18) {
                Label("Add a provider key once", systemImage: "1.circle")
                Label("Scan an app’s connection QR", systemImage: "2.circle")
                Label("Review and approve requests", systemImage: "3.circle")
            }.font(.subheadline)
            AccountAuthenticationButtons(mode: .continue)
            Text("New here? Continuing creates your Keyala account. Returning users sign in to the same account.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            Text("An experimental personal project by Joseph Chen, built with care. Provider usage is billed separately.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            HStack { NavigationLink("Privacy & data") { PrivacyView() }; NavigationLink("Help & contact") { SupportView() } }.font(.footnote)
            if store.developerOptions { NavigationLink("Other sign-in options") { AccountView() } }
            InfoBanner()
        }.padding(24) }.background(KeyalaStyle.navy.ignoresSafeArea())
    }
}

struct SettingsView: View {
    var presentedInSheet = false
    @EnvironmentObject private var store: AppStore
    @Environment(\.openURL) private var openURL
    @Environment(\.scenePhase) private var scenePhase
    @AppStorage("allowSwipeOnce") private var allowSwipeOnce = false
    @AppStorage("requireDeviceAuthentication") private var requireDeviceAuthentication = false
    @AppStorage("appearance") private var appearance = AppearancePreference.system.rawValue
    @AppStorage("appLanguage") private var appLanguage = AppLanguage.system.rawValue
    @State private var showSwipeWarning = false
    @State private var canAuthenticate = false
    @State private var biometry: LABiometryType = .none
    @State private var notificationStatus: UNAuthorizationStatus?
    @State private var activeInfo: Info?

    private enum Info: String, Identifiable {
        case authentication, swipe, routing
        var id: Self { self }
        var title: LocalizedStringKey {
            switch self {
            case .authentication: "Approval verification"
            case .swipe: "Swipe to allow"
            case .routing: "OpenRouter routing"
            }
        }
    }

    var body: some View {
        Form {
            Section {
                R6PageTitle(title: "Settings")
                    .listRowInsets(EdgeInsets(top: 0, leading: 0, bottom: 0, trailing: 0))
                if store.infoMessage != nil { InfoBanner(areas: [.account, .notifications, .developer]) }
            }.listRowBackground(Color.clear).listRowSeparator(.hidden)
            Section {
                NavigationLink {
                    AccountView().toolbar(.visible, for: .navigationBar)
                } label: {
                    HStack(spacing: 12) {
                        accountAvatar
                        if let account = store.account { Text(account.displayEmail ?? localized("Account")) }
                        else { Text("Sign in") }
                    }.frame(minHeight: 44)
                }
            }
            Section("Approvals") {
                HStack(spacing: 6) {
                    Text(authenticationTitle).accessibilityHidden(true)
                    Spacer(minLength: 0)
                    infoButton(.authentication)
                    Toggle(authenticationTitle, isOn: $requireDeviceAuthentication)
                        .labelsHidden().disabled(!canAuthenticate && !requireDeviceAuthentication)
                }.frame(minHeight: 44)
                HStack(spacing: 6) {
                    Text("Swipe to allow").accessibilityHidden(true)
                    Spacer(minLength: 0)
                    infoButton(.swipe)
                    Toggle("Swipe to allow", isOn: Binding(get: { allowSwipeOnce }, set: { value in
                        if value { showSwipeWarning = true } else { allowSwipeOnce = false }
                    })).labelsHidden()
                }.frame(minHeight: 44)
                Toggle("Notifications", isOn: Binding(get: { store.notificationsEnabled }, set: { enabled in
                    if enabled { Task { await manageNotifications() } }
                    else { store.disableNotifications() }
                })).disabled(notificationStatus == nil || notificationStatus == .denied)
                if notificationStatus == .denied {
                    Button("Enable in system settings") {
                        if let url = URL(string: UIApplication.openNotificationSettingsURLString) { openURL(url) }
                    }
                }
            }
            Section("Billing") {
                routingRow
                if store.account != nil && !store.demoMode {
                    NavigationLink {
                        UsageConnectionsView().toolbar(.visible, for: .navigationBar)
                    } label: {
                        LabeledContent("Usage connections", value: store.usageConnections.count.formatted())
                    }
                }
            }
            Section {
                NavigationLink {
                    Form { LanguagePicker().pickerStyle(.inline) }
                        .localizedNavigationTitle("Language").navigationBarTitleDisplayMode(.inline)
                        .toolbar(.visible, for: .navigationBar)
                } label: {
                    LabeledContent("Language", value: (AppLanguage(rawValue: appLanguage) ?? .system).title)
                }
                NavigationLink {
                    Form {
                        Picker("Appearance", selection: $appearance) {
                            ForEach(AppearancePreference.allCases) { option in
                                Text(LocalizedStringKey(option.title)).tag(option.rawValue)
                            }
                        }.pickerStyle(.inline)
                    }
                        .localizedNavigationTitle("Appearance").navigationBarTitleDisplayMode(.inline)
                        .toolbar(.visible, for: .navigationBar)
                } label: {
                    LabeledContent("Appearance") {
                        Text(LocalizedStringKey((AppearancePreference(rawValue: appearance) ?? .system).title))
                    }
                }
            }
            Section {
                NavigationLink("Help") {
                    Form {
                        NavigationLink("Getting started") { FirstUseGuideView() }
                        NavigationLink("Help & contact") { SupportView() }
                    }.localizedNavigationTitle("Help").navigationBarTitleDisplayMode(.inline)
                        .toolbar(.visible, for: .navigationBar)
                }
                NavigationLink("Privacy") { PrivacyView().toolbar(.visible, for: .navigationBar) }
                NavigationLink("About") {
                    Form { Text("Keyala is a non-commercial concept project: Keyala charges nothing, you pay your providers directly (a coupon is paid by its issuer), and the best part is having fun building it.").font(.footnote) }
                        .localizedNavigationTitle("About").navigationBarTitleDisplayMode(.inline)
                        .toolbar(.visible, for: .navigationBar)
                }
                NavigationLink("Developer options") { DeveloperOptionsView().toolbar(.visible, for: .navigationBar) }
            }
        }
        .listSectionSpacing(12)
        .modifier(R6PageSwipe(tab: 3, enabled: !presentedInSheet))
        .scrollContentBackground(.hidden).background(KeyalaStyle.navy)
        .toolbar(presentedInSheet ? .visible : .hidden, for: .navigationBar)
        .task(id: scenePhase) {
            guard scenePhase == .active else { return }
            let context = LAContext()
            canAuthenticate = context.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil)
            biometry = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) ? context.biometryType : .none
            await readNotificationStatus()
        }
        .task(id: store.contextGeneration) {
            await store.loadRoutingPreferences()
            try? await store.loadUsageConnections()
        }
        .alert("Allow requests with a swipe?", isPresented: $showSwipeWarning) {
            Button("Turn on", role: .destructive) { allowSwipeOnce = true }
            Button("Keep off", role: .cancel) {}
        } message: {
            Text("This can skip the review sheet. Someone holding your unlocked phone could approve spending when device verification is off. Only a loaded request with an estimate of $0.05 or less can be allowed, for this call only. Estimates are not guaranteed final charges.")
            Text("Agent and sponsored requests always open review.")
        }
    }

    private var accountAvatar: some View {
        Group {
            if let initial = store.account?.displayEmail?.first { Text(String(initial).uppercased()) }
            else { Image(systemName: "person") }
        }.font(.subheadline.weight(.semibold)).foregroundStyle(KeyalaStyle.buttonText)
            .frame(width: 36, height: 36).background(KeyalaStyle.teal, in: Circle())
            .accessibilityHidden(true)
    }

    private var authenticationTitle: LocalizedStringKey {
        switch biometry {
        case .faceID: "Face ID to approve"
        case .touchID: "Touch ID to approve"
        default: "Passcode to approve"
        }
    }

    @ViewBuilder private var routingRow: some View {
        if store.account == nil {
            NavigationLink {
                AccountView().toolbar(.visible, for: .navigationBar)
            } label: {
                LabeledContent { Text("Sign in") } label: { routingLabel }
            }
        } else {
            HStack(spacing: 6) {
                routingLabel
                    .accessibilityHidden(store.routingPreferencesLoaded &&
                        (store.routingPreferences.openRouterForDirectAPIs || store.keys.contains { $0.provider == .openRouter }))
                Spacer(minLength: 0)
                infoButton(.routing)
                if !store.routingPreferencesLoaded {
                    Text("Offline").foregroundStyle(KeyalaStyle.muted)
                } else if !store.routingPreferences.openRouterForDirectAPIs && !store.keys.contains(where: { $0.provider == .openRouter }) {
                    Button("Add key") { NotificationCenter.default.post(name: .keyalaOpenKeys, object: Provider.openRouter) }
                        .buttonStyle(.borderless).frame(minHeight: 44)
                } else {
                    Toggle("Use OpenRouter for OpenAI and Anthropic", isOn: Binding(
                        get: { store.routingPreferences.openRouterForDirectAPIs },
                        set: { enabled in Task { await store.setOpenRouterRouting(enabled) } }
                    )).labelsHidden().disabled(store.updatingRoutingPreferences)
                }
            }.frame(minHeight: 44)
        }
    }

    private var routingLabel: some View {
        HStack(spacing: 4) {
            ProviderMark(provider: .openAI, size: 22)
            ProviderMark(provider: .anthropic, size: 22)
            Text("via OpenRouter").font(.subheadline)
        }.accessibilityElement(children: .ignore)
            .accessibilityLabel("Use OpenRouter for OpenAI and Anthropic")
    }

    private func infoButton(_ info: Info) -> some View {
        Button { activeInfo = info } label: {
            Image(systemName: "info.circle").foregroundStyle(KeyalaStyle.muted)
                .frame(minWidth: 44, minHeight: 44).contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .accessibilityLabel(Text(info.title))
        .accessibilityHint("Shows more information")
        .popover(isPresented: Binding(get: { activeInfo == info }, set: { if !$0 && activeInfo == info { activeInfo = nil } })) {
            Text(infoMessage(info)).font(.footnote).fixedSize(horizontal: false, vertical: true)
                .padding(14).frame(maxWidth: 280)
                .presentationCompactAdaptation(.popover)
        }
    }

    private func infoMessage(_ info: Info) -> LocalizedStringKey {
        switch info {
        case .authentication:
            if !canAuthenticate { return "Set up a device passcode or biometrics in iPhone Settings to enable approval verification." }
            return "Use Face ID, Touch ID or your device passcode before allowing a request."
        case .swipe:
            return "One app call estimated at $0.05 or less can skip review. Agent and sponsored requests always open review."
        case .routing:
            return "Only new apps. They go through OpenRouter and its providers, at OpenRouter prices. Connected apps keep their route."
        }
    }

    private func readNotificationStatus() async {
        let status = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
        if !Task.isCancelled { notificationStatus = status }
    }

    private func manageNotifications() async {
        await store.requestNotifications()
        await readNotificationStatus()
    }
}

struct DeveloperOptionsView: View {
    @EnvironmentObject private var store: AppStore
    @State private var serverDraft = ""
    var body: some View {
        Form {
            Section {
                Toggle("Enable developer options", isOn: $store.developerOptions).disabled(store.demoMode || store.serverURL != AppPreferences.productionURL).onChange(of: store.developerOptions) { _, _ in store.saveSettings() }
                Text(store.demoMode || store.serverURL != AppPreferences.productionURL ? "Turn off sample data and select production before hiding developer options." : "For building and testing integrations. Normal use connects to Keyala automatically.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
            if store.developerOptions {
                Section("Offline samples") {
                    Toggle("Use sample data", isOn: Binding(get: { store.demoMode }, set: { value in Task { await store.setDemo(value) } }))
                    Text("Fake requests and grants on this device only. No network requests, real keys, provider calls or charges. Switching this setting signs you out.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    Text("To test a real integration without provider charges, run a private backend with KEYALA_VENDOR_MOCK=1 and fake keys. This switch cannot change a server’s mock setting.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                }
                Section("Server") {
                    Button("Use production") { store.useServer(AppPreferences.productionURL); serverDraft = store.serverURL }
                    Button("Use staging") { store.useServer(AppPreferences.stagingURL); serverDraft = store.serverURL }
                    Button("Use review server") { store.useServer(AppPreferences.reviewURL); serverDraft = store.serverURL }
                    TextField("Custom HTTPS URL", text: $serverDraft).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                    Button("Use custom server") { store.useServer(serverDraft) }.disabled(serverDraft == store.serverURL || store.demoMode)
                    Toggle("Allow HTTP for localhost", isOn: $store.allowLocalHTTP).onChange(of: store.allowLocalHTTP) { _, _ in store.saveSettings() }
                    Text("Changing servers signs you out. Remote servers require HTTPS; local HTTP is for a private development backend only.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    LabeledContent("Current", value: store.serverURL).font(.caption)
                }.disabled(store.demoMode)
                if !store.demoMode { Section { NavigationLink("Development sign-in") { AccountView() } } }
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Developer options")
            .onAppear { serverDraft = store.serverURL }
    }
}

enum ConnectEntry { case scan, manual, link }

struct ConnectAppView: View {
    @State private var reportContext: ReportContext?
    var addingKey = false
    var entry: ConnectEntry = .link
    @FocusState private var focusCode: Bool
    @State private var didFocus = false
    var initialCode: String? = nil
    var screenshotPreview: ConnectPreview? = nil
    var screenshotReview = false
    @State private var didAutoScan = false
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var code = ""
    @State private var reviewRequested = false
    @State private var previewRequestRevision = 0
    @State private var pairing: (code: String, generation: Int, preview: ConnectPreview)?
    @State private var showScanner = false
    @State private var scannerGeneration: Int?
    @State private var scannerLinkGeneration: Int?
    @State private var scannedValue: String?
    @State private var setupLink = ""
    @State private var scannerError: String?
    @State private var showPairPolicy = false
    @State private var selectedKeyID: String?
    @State private var useOwnKey = false
    @State private var deciding = false
    @State private var loading = false
    private var enteredCode: String? { PairingLink.code(from: code) }
    private var couponCode: String? { CouponLink.code(from: code) }
    private var reviewedAgentPairing: (code: String, generation: Int, preview: ConnectPreview)? {
        guard let pairing, pairing.code == enteredCode, pairing.generation == store.contextGeneration,
              pairing.preview.isAgent else { return nil }
        return pairing
    }
    private var isAgentCodeEntry: Bool { !addingKey && couponCode == nil && pairing == nil }
    private var codeEntryBinding: Binding<String> {
        Binding(get: { code }, set: { value in
            guard value != code else { return }
            code = PairingLink.edited(value, server: store.serverURL)
            reviewRequested = false
            pairing = nil
            selectedKeyID = nil
        })
    }
    private var agentCodeEntry: some View {
        Form {
            if entry == .scan || scannerError != nil {
                Section {
                    Button { Task { await openScanner() } } label: {
                        Label("Scan QR code", systemImage: "qrcode.viewfinder")
                    }.disabled(deciding || loading)
                    if let scannerError {
                        Text(LocalizedStringKey(scannerError)).font(.footnote).foregroundStyle(KeyalaStyle.warning)
                    }
                }
            }
            Section("Connection code") {
                TextField("KY-…", text: codeEntryBinding)
                    .focused($focusCode)
                    .task {
                        guard entry == .manual, !didFocus, code.isEmpty else { return }
                        didFocus = true
                        code = "KY-"
                        await Task.yield()
                        focusCode = true
                    }
                    .textInputAutocapitalization(.characters).autocorrectionDisabled().disabled(deciding)
                if loading { ProgressView("Loading connection…") }
                Button("Review") { previewRequestRevision += 1; reviewRequested = true }
                    .disabled(deciding || enteredCode == nil || !PairingLink.matchesServer(code, activeServer: store.serverURL))
                if enteredCode != nil && !PairingLink.matchesServer(code, activeServer: store.serverURL) {
                    Text("This connection belongs to a different Keyala server. Choose the matching server in Settings > Developer options, then scan again. Your server has not changed.")
                        .font(.footnote).foregroundStyle(KeyalaStyle.warning)
                }
                if !code.isEmpty && code != "KY-" && enteredCode == nil {
                    Text("Enter the KY- connection code.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                }
            }
        }
        .scrollContentBackground(.hidden)
    }
    private var previewTaskID: String { "\(store.contextGeneration):\(store.account?.id ?? ""):\(code):\(reviewRequested):\(previewRequestRevision)" }

    var body: some View {
        Group {
            if store.account == nil && !store.demoMode {
                VStack(alignment: .leading, spacing: 16) {
                    Text("Sign in to review this connection").font(.headline)
                    Text("Your pairing link will stay here while you sign in.").foregroundStyle(KeyalaStyle.muted)
                    AccountView()
                }.padding(.top)
            } else if let pairing = reviewedAgentPairing {
                agentReviewScreen(pairing)
            } else if isAgentCodeEntry {
                agentCodeEntry
            } else {
                Form {
                    Section {
                        Button { Task { await openScanner() } } label: { Label("Scan QR code", systemImage: "qrcode.viewfinder").font(.headline).frame(maxWidth: .infinity).padding(8) }.disabled(deciding)
                        Text(addingKey ? "Scan the key setup QR on your computer. You’ll approve this computer before it can send a key." : "Scan the app’s connection QR or a coupon QR. You can also open its link on this phone.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                        if let scannerError { Text(scannerError).font(.footnote).foregroundStyle(KeyalaStyle.warning) }
                    }
                    if addingKey {
                        Section("Can’t scan? Paste the setup link") {
                            HStack {
                                TextField("https://…/enroll/en_…", text: $setupLink).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                                PasteButton(payloadType: String.self) { values in if let value = values.first { setupLink = value.trimmingCharacters(in: .whitespacesAndNewlines) } }.labelStyle(.iconOnly)
                            }
                            Button("Review setup link") { _ = store.acceptEnrollment(setupLink) }.disabled(EnrollmentLink.id(from: setupLink) == nil)
                        }
                    } else { Section("Can’t scan? Enter the code") {
                        TextField("Connection code", text: Binding(get: { code }, set: { value in
                            guard value != code else { return }
                            code = value
                            reviewRequested = false
                            pairing = nil
                            selectedKeyID = nil
                        })).textInputAutocapitalization(.never).autocorrectionDisabled().disabled(deciding)
                        if loading { ProgressView("Loading connection…") }
                        else if couponCode != nil {
                            Button("Review coupon") { _ = store.acceptCoupon(code) }.disabled(deciding)
                        } else if enteredCode != nil && PairingLink.matchesServer(code, activeServer: store.serverURL) {
                            Button("Review") { previewRequestRevision += 1; reviewRequested = true }.disabled(deciding)
                        }
                        else if enteredCode != nil && !PairingLink.matchesServer(code, activeServer: store.serverURL) {
                            Text("This connection belongs to a different Keyala server. Choose the matching server in Settings > Developer options, then scan again. Your server has not changed.").font(.footnote).foregroundStyle(KeyalaStyle.warning)
                        }
                        else if !code.isEmpty && enteredCode == nil { Text("Enter the KY- connection code or KC- coupon code.").font(.footnote).foregroundStyle(KeyalaStyle.muted) }
                    } }
                    if let pairing, pairing.code == enteredCode, pairing.generation == store.contextGeneration {
                        let preview = pairing.preview
                        Section("Review connection") {
                            if preview.isAgent {
                                AgentTerminalTile()
                                AgentIdentity(clientLabel: preview.clientLabel)
                            } else {
                                Text(preview.app.name).font(.title2.bold())
                                if let host = preview.sourceHost {
                                    Label("From \(host)", systemImage: "globe").font(.headline).textSelection(.enabled)
                                    Text("Check that this host matches the page you’re using.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                                } else {
                                    Label("Unverified app: name chosen by the developer", systemImage: "exclamationmark.triangle").foregroundStyle(KeyalaStyle.warning)
                                }
                            }
                            if !preview.alternativeKeys.isEmpty {
                                Toggle("Use my own key", isOn: $useOwnKey).disabled(deciding)
                            }
                            if let coupon = preview.coupon, !useOwnKey {
                                if let claimed = coupon.coupon { CouponDetails(coupon: claimed) }
                                else { CouponOfferDetails(preview: coupon) }
                                Text("This connection uses sponsored credit for eligible calls. Your own keys stay unused. Every call needs your approval.")
                                    .font(.footnote).foregroundStyle(KeyalaStyle.muted)
                                if coupon.canConnect {
                                    Button(coupon.coupon == nil ? "Claim coupon and connect" : "Connect with coupon") { decide(approve: true) }.disabled(deciding)
                                } else {
                                    Text("This coupon is unavailable for this connection.").foregroundStyle(KeyalaStyle.warning)
                                }
                            } else if preview.isAgent {
                                let eligible = store.keys.filter { $0.provider == preview.keyProvider }
                                LabeledContent("Data goes to") {
                                    HStack(spacing: 6) {
                                        ProviderMark(provider: preview.vendor, size: 18).accessibilityHidden(true)
                                        Text(preview.vendor.rawValue == "gemini" ? "Google Gemini" : preview.vendor.title)
                                    }
                                }
                                if eligible.isEmpty {
                                    NavigationLink("Add your \(preview.keyProvider.title) key first") { VaultView(returnConnectCode: pairing.code, suggestedProvider: preview.keyProvider) }
                                } else {
                                    Picker("Key", selection: $selectedKeyID) {
                                        Text("Choose a key").tag(nil as String?)
                                        ForEach(eligible) { key in Text(key.selectionTitle).tag(Optional(key.id)) }
                                    }
                                }
                                LabeledContent("Each call", value: "Asks you first")
                                LabeledContent("Ends", value: "In 24 hours")
                            } else {
                                if preview.keyProvider == preview.vendor { Text("Requests access to your \(preview.vendor.title) key.") }
                                else { Text("Requests the \(preview.vendor.title) API through OpenRouter.") }
                                if preview.keyProvider == .openRouter && preview.vendor != .openRouter {
                                    Label("Billed through OpenRouter credits", systemImage: "arrow.triangle.branch").foregroundStyle(KeyalaStyle.teal)
                                    Text("This connection uses supported models through OpenRouter, including its downstream providers, instead of a direct provider key.").font(.footnote)
                                }
                                let eligible = useOwnKey ? preview.alternativeKeys : store.keys.filter { $0.provider == preview.keyProvider }
                                if eligible.isEmpty {
                                    NavigationLink("Add your \(preview.keyProvider.title) key first") { VaultView(returnConnectCode: pairing.code, suggestedProvider: preview.keyProvider) }
                                } else {
                                    Picker("Key for this app", selection: $selectedKeyID) {
                                        Text("Choose a key").tag(nil as String?)
                                        ForEach(eligible) { key in
                                            Text(key.selectionTitle).tag(Optional(key.id))
                                        }
                                    }
                                }
                                Text("Each call needs your approval at first. Change access later in Connected apps.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                                Button(!preview.isAgent && preview.requiresAsk == false ? "Choose access" : "Connect and ask each time") {
                                    if !preview.isAgent && preview.requiresAsk == false { showPairPolicy = true } else { decide(approve: true) }
                                }.disabled(deciding || !eligible.contains { $0.id == selectedKeyID })
                            }
                            if !preview.isAgent { Button("Deny connection", role: .destructive) { decide(approve: false) }.disabled(deciding) }
                        }
                    }
                }
                .safeAreaInset(edge: .bottom) {
                    if let pairing, pairing.preview.isAgent, pairing.generation == store.contextGeneration {
                        HStack(spacing: 12) {
                            Button("Deny", role: .destructive) { decide(approve: false) }.buttonStyle(.bordered)
                            Button("Connect") { decide(approve: true) }.buttonStyle(.borderedProminent).tint(KeyalaStyle.teal).foregroundStyle(KeyalaStyle.buttonText)
                                .disabled(deciding || !store.keys.contains { $0.id == selectedKeyID && $0.provider == pairing.preview.keyProvider })
                        }.controlSize(.large).padding(.horizontal, 16).padding(.vertical, 10).background(KeyalaStyle.navy)
                    }
                }
                .scrollContentBackground(.hidden)
            }
        }.background(KeyalaStyle.navy).localizedNavigationTitle(addingKey ? "Scan key setup QR" : (reviewedAgentPairing != nil ? "Review connection" : (isAgentCodeEntry ? "Connect" : "Connect an app"))).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } } }
            .onAppear {
                if let initialCode { code = initialCode }
                if entry == .link, let pending = store.pendingConnectCode { code = pending }
                if let screenshotPreview, let codeValue = enteredCode {
                    pairing = (codeValue, store.contextGeneration, screenshotPreview)
                    reviewRequested = screenshotReview
                }
            }
            .task {
                guard entry == .scan, !didAutoScan,
                      store.account != nil || store.demoMode else { return }
                didAutoScan = true
                await openScanner()
            }
            .onChange(of: store.pendingConnectCode) { _, value in if let value { code = value; reviewRequested = false; showScanner = false } }
            .onChange(of: store.linkGeneration) { _, _ in scannedValue = nil; showScanner = false }
            .onChange(of: store.contextGeneration) { _, _ in pairing = nil; selectedKeyID = nil; showPairPolicy = false; showScanner = false; scannerGeneration = nil }
            .task(id: previewTaskID) { await loadPreview() }
            .sheet(item: $reportContext) { context in NavigationStack { SupportReport(context: context) } }
            .alert("Keyala", isPresented: $store.showError) {
                Button("Report a problem") { reportContext = ReportContext(error: store.reportCode) }
                Button("OK", role: .cancel) { }
            } message: { Text(store.errorMessage) }
            .sheet(isPresented: $showPairPolicy) { ApprovalPolicyView { policy in showPairPolicy = false; decide(approve: true, policy: policy) } }
            .sheet(isPresented: $showScanner, onDismiss: processScannedValue) {
                NavigationStack {
                    QRScannerView { value in
                        guard showScanner, scannerGeneration == store.contextGeneration, scannerLinkGeneration == store.linkGeneration else { return }
                        scannedValue = value
                        showScanner = false
                    } onError: {
                        guard showScanner, scannerGeneration == store.contextGeneration else { return }
                        scannerError = addingKey ? "Camera scanning is unavailable. Paste the setup link below." : "Camera scanning is unavailable. Enter the connection code instead."; showScanner = false
                    }
                    .overlay { QRScanGuide() }
                    .ignoresSafeArea(edges: .bottom).localizedNavigationTitle(addingKey ? "Scan key setup QR" : "Scan Keyala QR")
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { showScanner = false } } }
                }
            }
    }
    private func agentReviewScreen(_ pairing: (code: String, generation: Int, preview: ConnectPreview)) -> some View {
        let preview = pairing.preview
        let eligible = store.keys.filter { $0.provider == preview.keyProvider }
        return ScrollView {
            VStack(spacing: 20) {
                AgentTerminalTile(size: 68)
                AgentIdentity(clientLabel: preview.clientLabel, centered: true)
                Card {
                    VStack(spacing: 0) {
                        LabeledContent("Data goes to") {
                            HStack(spacing: 6) {
                                ProviderMark(provider: preview.vendor, size: 18).accessibilityHidden(true)
                                Text(preview.vendor.rawValue == "gemini" ? "Google Gemini" : preview.vendor.title)
                            }
                        }.frame(minHeight: 52)
                        Divider().overlay(KeyalaStyle.line)
                        if eligible.isEmpty {
                            LabeledContent("Key") {
                                NavigationLink("Add your \(preview.keyProvider.title) key first") {
                                    VaultView(returnConnectCode: pairing.code, suggestedProvider: preview.keyProvider)
                                }
                            }.frame(minHeight: 56)
                        } else {
                            LabeledContent("Key") {
                                Picker("Key", selection: $selectedKeyID) {
                                    Text("Choose a key").tag(nil as String?)
                                    ForEach(eligible) { key in Text(key.selectionTitle).tag(Optional(key.id)) }
                                }.labelsHidden()
                            }.frame(minHeight: 56)
                        }
                        Divider().overlay(KeyalaStyle.line)
                        LabeledContent("Each call", value: "Asks you first").frame(minHeight: 52)
                        Divider().overlay(KeyalaStyle.line)
                        LabeledContent("Ends", value: "In 24 hours").frame(minHeight: 52)
                    }.padding(.horizontal, 14)
                }
                Spacer(minLength: 0)
            }.padding(20)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            HStack(spacing: 12) {
                Button(role: .destructive) { decide(approve: false) } label: {
                    Text("Deny").frame(maxWidth: .infinity).padding(.vertical, 10)
                }.buttonStyle(.bordered).frame(maxWidth: .infinity)
                Button { decide(approve: true) } label: {
                    Text("Connect").frame(maxWidth: .infinity).padding(.vertical, 10)
                }
                    .buttonStyle(.borderedProminent).tint(KeyalaStyle.teal).foregroundStyle(KeyalaStyle.buttonText)
                    .frame(maxWidth: .infinity)
                    .disabled(deciding || !eligible.contains { $0.id == selectedKeyID && $0.provider == preview.keyProvider })
            }
            .controlSize(.large).padding(.horizontal, 20).padding(.vertical, 12)
            .frame(maxWidth: .infinity).background(KeyalaStyle.navy)
        }
        .onAppear { selectSingleEligibleKey() }
        .onChange(of: store.keys.map(\.id)) { _, _ in selectSingleEligibleKey() }
    }

    private func selectSingleEligibleKey() {
        guard let pairing = reviewedAgentPairing else { return }
        let eligible = store.keys.filter { $0.provider == pairing.preview.keyProvider }
        if eligible.count == 1 { selectedKeyID = eligible[0].id }
        else if eligible.isEmpty { selectedKeyID = nil }
    }

    private func loadPreview() async {
        guard screenshotPreview == nil else { return }
        pairing = nil
        selectedKeyID = nil
        useOwnKey = false
        loading = false
        guard reviewRequested, let value = enteredCode, store.account != nil || store.demoMode else { return }
        guard PairingLink.matchesServer(code, activeServer: store.serverURL) else { return }
        let generation = store.contextGeneration
        loading = true
        defer { if generation == store.contextGeneration { loading = false } }
        guard let preview = await store.connectPreview(code: value), !Task.isCancelled,
              generation == store.contextGeneration, enteredCode == value else { return }
        pairing = (value, generation, preview)
        let eligible = preview.coupon == nil ? store.keys.filter { $0.provider == preview.keyProvider } : preview.alternativeKeys
        if eligible.count == 1 { selectedKeyID = eligible.first?.id }
    }
    private func decide(approve: Bool, policy: Policy = .once) {
        guard !deciding, let pairing, pairing.code == enteredCode, pairing.generation == store.contextGeneration else { return }
        let needsKey = approve && (pairing.preview.coupon == nil || useOwnKey)
        let keyID = needsKey ? selectedKeyID : nil
        if needsKey {
            let eligible = useOwnKey ? pairing.preview.alternativeKeys : store.keys
            guard let keyID, eligible.contains(where: { $0.id == keyID && $0.provider == pairing.preview.keyProvider }) else { return }
        }
        deciding = true
        Task {
            defer { deciding = false }
            if await store.connectDecision(code: pairing.code, approve: approve, policy: policy, preview: pairing.preview, keyID: keyID),
               enteredCode == pairing.code, pairing.generation == store.contextGeneration {
                if store.pendingConnectCode == pairing.code { store.pendingConnectCode = nil }
                dismiss()
            } else if approve, pairing.generation == store.contextGeneration {
                await loadPreview()
            }
        }
    }
    private func processScannedValue() {
        guard let value = scannedValue, scannerGeneration == store.contextGeneration, scannerLinkGeneration == store.linkGeneration else { return }
        scannedValue = nil
        code = ""; pairing = nil
        if CouponLink.code(from: value) != nil { _ = store.acceptCoupon(value) }
        else if WebLoginLink.id(from: value) != nil { _ = store.acceptWebLogin(value) }
        else if EnrollmentLink.id(from: value) != nil { _ = store.acceptEnrollment(value) }
        else if PairingLink.code(from: value) != nil {
            if store.acceptPairing(value), let scanned = store.pendingConnectCode { code = scanned }
        } else { scannerError = "Scan a Keyala connection, coupon, web sign-in or key setup QR." }
    }

    private func openScanner() async {
        let generation = store.contextGeneration
        let linkGeneration = store.linkGeneration
        guard DataScannerViewController.isSupported else { scannerError = addingKey ? "QR scanning isn’t available on this device. Paste the setup link below instead." : "QR scanning isn’t available on this device. Enter the code instead."; return }
        let granted = await AVCaptureDevice.requestAccess(for: .video)
        guard generation == store.contextGeneration, linkGeneration == store.linkGeneration, !Task.isCancelled else { return }
        guard granted else { scannerError = addingKey ? "Camera access is off. Enable it in iPhone Settings, or paste the setup link below." : "Camera access is off. Enable it in iPhone Settings, or enter the code instead."; return }
        guard DataScannerViewController.isAvailable else { scannerError = addingKey ? "Camera scanning is unavailable. Paste the setup link below." : "Camera scanning is unavailable. Enter the code instead."; return }
        scannerError = nil
        scannerGeneration = generation
        scannerLinkGeneration = store.linkGeneration
        scannedValue = nil
        showScanner = true
    }
}

struct ComputerKeySetupView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        Form {
            Section("On your computer") {
                Text("Open this address in your computer’s browser:")
                if let url = store.computerSetupURL {
                    Text(url.absoluteString).font(.callout.monospaced()).textSelection(.enabled)
                    ShareLink(item: url) { Label("Send setup link", systemImage: "square.and.arrow.up") }
                }
                Text("Choose a provider. The page will show a QR code; no Keyala password is needed on the computer.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
            Section("On this phone") {
                NavigationLink { ConnectAppView(addingKey: true) } label: { Label("Scan setup QR", systemImage: "qrcode.viewfinder").font(.headline) }
                Text("Check the server and provider, then approve the computer. Paste the key on the computer and confirm its last four characters here before saving.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
            Section {
                Text("Only a short-lived setup identifier is in the QR. Your key stays out of QR codes and phone enrollment screens.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Add from computer").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } } }
    }
}

struct EnrollmentView: View {
    let id: String
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var enrollment: KeyEnrollment?
    @State private var loading = false
    @State private var busy = false
    @State private var saved = false
    @State private var cancelled = false
    @State private var errorMessage: String?
    @State private var reload = 0
    @State private var viewToken = UUID()
    @State private var actionTask: Task<Void, Never>?
    private var loadID: String { "\(id):\(store.contextGeneration):\(store.account?.id ?? ""):\(reload)" }

    var body: some View {
        Group {
            if store.account == nil {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Sign in to add this key").font(.headline)
                    Text("The setup link will stay here while you sign in.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    AccountView()
                }.padding(.top)
            } else {
                Form {
                    Section("Key setup server") {
                        Label(store.serverHost, systemImage: "lock.shield").font(.headline).textSelection(.enabled)
                        Text("Check that this matches the address open on your computer. Approve only a setup you started yourself.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                    }
                    if let errorMessage {
                        Section {
                            Text(errorMessage).foregroundStyle(KeyalaStyle.warning)
                            Button("Check setup status") { reload += 1 }.disabled(busy)
                        }
                    }
                    if loading && enrollment == nil { Section { ProgressView("Loading key setup…") } }
                    if saved || enrollment?.status == "saved" {
                        Section {
                            Label("Key saved", systemImage: "checkmark.circle.fill").font(.headline).foregroundStyle(KeyalaStyle.teal)
                            Text("Your apps can use this provider with your permission. They never receive the key.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                            if store.canResumePairing {
                                Button("Continue connecting app") { continuePairing() }.fontWeight(.semibold).disabled(busy)
                            }
                            Button("Done") { dismiss() }
                        }
                    } else if cancelled || enrollment?.status == "cancelled" {
                        Section { Text("Key setup cancelled. Nothing from this setup will be saved.") }
                    } else if let enrollment {
                        Section(enrollment.vendor.title) {
                            if enrollment.isExpired || enrollment.status == "expired" {
                                Text("This setup has expired. Start a new setup on your computer.")
                            } else if enrollment.canClaim {
                                Text("Allow the computer showing this QR to submit one \(enrollment.vendor.title) key to your account.")
                                Text("The key will only be saved after you review and confirm it here.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                                Button("Approve this computer") { claim(enrollment) }.fontWeight(.semibold).disabled(busy || errorMessage != nil)
                            } else if enrollment.status == "claimed" {
                                ProgressView("Waiting for your computer…")
                                Text("Create or copy your key in the provider’s console, then paste it on the computer’s Keyala page. Keep this screen open.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                                Button("Cancel key setup", role: .destructive) { cancel(enrollment) }.disabled(busy)
                            } else if enrollment.canConfirm {
                                Text("Review the submitted key").font(.headline)
                                LabeledContent("Provider", value: enrollment.vendor.title)
                                LabeledContent("New key ending", value: enrollment.last4 ?? "")
                                Text("Check that these last four characters match the key you pasted. The full key is never sent to this phone.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                                Button("Save this key") { confirm(enrollment) }.fontWeight(.semibold).disabled(busy || errorMessage != nil)
                                Button("Cancel key setup", role: .destructive) { cancel(enrollment) }.disabled(busy)
                            } else {
                                Text("This setup is no longer available. Start again on your computer.")
                            }
                        }
                        if busy { Section { ProgressView("Updating setup…") } }
                    }
                }.scrollContentBackground(.hidden)
            }
        }.background(KeyalaStyle.navy).localizedNavigationTitle("Add provider key").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
            .task(id: loadID) { await loadAndPoll() }
            .onChange(of: store.contextGeneration) { _, _ in
                actionTask?.cancel(); viewToken = UUID(); enrollment = nil; saved = false; cancelled = false; busy = false; errorMessage = nil
            }
            .onDisappear { actionTask?.cancel(); viewToken = UUID() }
    }

    private func loadAndPoll() async {
        let token = UUID(); viewToken = token
        guard store.account != nil, !store.demoMode else { return }
        loading = true; errorMessage = nil; enrollment = nil
        defer { if viewToken == token { loading = false } }
        do {
            while !Task.isCancelled {
                let result = try await store.enrollment(id: id)
                guard viewToken == token, !Task.isCancelled, result.id == id else { return }
                enrollment = result
                guard result.shouldPoll else { return }
                try await Task.sleep(for: .seconds(2))
            }
        } catch {
            guard viewToken == token, !Task.isCancelled, !(error is CancellationError) else { return }
            errorMessage = error.localizedDescription
        }
    }
    private func continuePairing() {
        guard !busy else { return }
        let generation = store.contextGeneration
        busy = true
        actionTask = Task {
            defer { if generation == store.contextGeneration { busy = false } }
            await store.resumePairingAfterKeySetup()
        }
    }
    private func claim(_ preview: KeyEnrollment) {
        guard !busy, preview.id == id else { return }
        guard preview.canClaim else { errorMessage = "This setup has expired. Start again on your computer."; reload += 1; return }
        let generation = store.contextGeneration; let token = viewToken
        busy = true; errorMessage = nil
        actionTask = Task {
            defer { if generation == store.contextGeneration { busy = false } }
            do {
                let result = try await store.claimEnrollment(id: id)
                guard generation == store.contextGeneration, viewToken == token, !Task.isCancelled,
                      result.id == id, result.vendor == preview.vendor else { return }
                enrollment = result
                reload += 1
            } catch {
                if generation == store.contextGeneration, viewToken == token, !Task.isCancelled { errorMessage = "Could not confirm computer approval. Check setup status before trying again. " + error.localizedDescription }
            }
        }
    }
    private func confirm(_ candidate: KeyEnrollment) {
        guard !busy, candidate.id == id else { return }
        guard candidate.canConfirm else { errorMessage = "This setup has expired. Start again on your computer."; reload += 1; return }
        let generation = store.contextGeneration; let token = viewToken
        busy = true; errorMessage = nil
        actionTask = Task {
            defer { if generation == store.contextGeneration { busy = false } }
            do {
                try await store.confirmEnrollment(candidate)
                guard generation == store.contextGeneration, viewToken == token, !Task.isCancelled else { return }
                saved = true
                if store.pendingEnrollmentID == id { store.pendingEnrollmentID = nil }
            } catch {
                if generation == store.contextGeneration, viewToken == token, !Task.isCancelled { errorMessage = "Could not confirm that the key was saved. Check setup status before trying again. " + error.localizedDescription }
            }
        }
    }
    private func cancel(_ preview: KeyEnrollment) {
        guard !busy, preview.id == id, ["claimed", "submitted"].contains(preview.status) else { return }
        let generation = store.contextGeneration; let token = viewToken
        busy = true; errorMessage = nil
        actionTask = Task {
            defer { if generation == store.contextGeneration { busy = false } }
            do {
                try await store.cancelEnrollment(id: id)
                guard generation == store.contextGeneration, viewToken == token, !Task.isCancelled else { return }
                cancelled = true
            } catch {
                if generation == store.contextGeneration, viewToken == token, !Task.isCancelled { errorMessage = error.localizedDescription }
            }
        }
    }
}

/// Visual guide only. VisionKit keeps detecting across the entire preview.
struct QRScanGuide: View {
    var body: some View {
        Canvas { context, size in
            let side = min(360, min(size.width, size.height) * 0.72)
            let box = CGRect(x: (size.width - side) / 2, y: (size.height - side) / 2, width: side, height: side)
            let radius = side * 0.06
            let window = Path(roundedRect: box, cornerRadius: radius)
            var mask = Path(CGRect(origin: .zero, size: size))
            mask.addPath(window)
            context.fill(mask, with: .color(.black.opacity(0.32)), style: FillStyle(eoFill: true))
            context.stroke(window, with: .color(.white.opacity(0.35)), lineWidth: 1)

            context.translateBy(x: box.midX, y: box.midY)
            let edge = -side / 2
            var corner = Path()
            corner.move(to: CGPoint(x: edge, y: edge + side * 0.15))
            corner.addArc(tangent1End: CGPoint(x: edge, y: edge),
                          tangent2End: CGPoint(x: 0, y: edge), radius: radius)
            corner.addLine(to: CGPoint(x: edge + side * 0.15, y: edge))
            for _ in 0..<4 {
                context.stroke(corner, with: .color(.white.opacity(0.92)),
                               style: StrokeStyle(lineWidth: 4, lineCap: .round))
                context.rotate(by: .degrees(90))
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct QRScannerView: UIViewControllerRepresentable {
    let onScan: (String) -> Void
    let onError: () -> Void
    func makeCoordinator() -> Coordinator { Coordinator(onScan: onScan, onError: onError) }
    func makeUIViewController(context: Context) -> DataScannerViewController {
        let controller = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .balanced, recognizesMultipleItems: false, isHighFrameRateTrackingEnabled: false, isHighlightingEnabled: true)
        controller.delegate = context.coordinator
        do { try controller.startScanning() } catch { DispatchQueue.main.async { onError() } }
        return controller
    }
    func updateUIViewController(_ controller: DataScannerViewController, context: Context) { }
    static func dismantleUIViewController(_ controller: DataScannerViewController, coordinator: Coordinator) { controller.stopScanning() }
    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        let onScan: (String) -> Void
        let onError: () -> Void
        private var delivered = false
        init(onScan: @escaping (String) -> Void, onError: @escaping () -> Void) { self.onScan = onScan; self.onError = onError }
        func dataScanner(_ dataScanner: DataScannerViewController, didAdd addedItems: [RecognizedItem], allItems: [RecognizedItem]) {
            guard !delivered else { return }
            for item in addedItems {
                if case .barcode(let barcode) = item, let value = barcode.payloadStringValue {
                    delivered = true; dataScanner.stopScanning(); onScan(value); return
                }
            }
        }
        func dataScanner(_ dataScanner: DataScannerViewController, becameUnavailableWithError error: DataScannerViewController.ScanningUnavailable) { onError() }
    }
}

extension String {
    var asDate: String {
        let formatter = ISO8601DateFormatter()
        let plain = formatter.date(from: self)
        formatter.formatOptions.insert(.withFractionalSeconds)
        guard let date = plain ?? formatter.date(from: self) else { return self }
        let output = DateFormatter(); output.locale = AppLanguage.selected.locale; output.dateStyle = .medium; output.timeStyle = .short
        return output.string(from: date)
    }
}


struct SupportView: View {
    @State private var reporting = false
    var body: some View {
        Form {
            Section("Contact") {
                Button { reporting = true } label: { Label("Report a problem", systemImage: "text.bubble") }
                    .sheet(isPresented: $reporting) { NavigationStack { SupportReport(context: ReportContext()) } }
                Link(destination: SupportContact.mailURL) { Label("Email support", systemImage: "envelope") }
                Text(SupportContact.email).textSelection(.enabled)
                Text("Include your app version and the steps that failed. Never send API keys, authorization headers, passwords or private prompts.").font(.footnote).foregroundStyle(KeyalaStyle.muted)
                LabeledContent("App version", value: (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.0") + " (" + (Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "1") + ")")
            }
            Section("Provider credits") {
                Text("Keyala beta is free. Model usage is billed separately to your provider account. A ChatGPT or Claude subscription does not supply API credits. OpenRouter uses its own balance.")
                Text("If a provider reports insufficient credits, check the billing account or project that issued your key. Adding a key does not add credits.")
            }
            Section("Lost phone or leaked access") {
                Text("On another iPhone, sign in to the same Keyala account. In Settings > Account, sign out other devices and stop all app permissions. Revoke a leaked provider key at the provider too; removing it from Keyala does not revoke it there.")
                ForEach(Provider.allCases) { provider in Link(provider.title, destination: provider.keysURL) }
            }
            Section("A request is uncertain") {
                Text("The provider may already have processed the request. Check its recorded status and your provider usage before starting another request. Keyala does not automatically retry an uncertain model call.")
            }
            Section("Connecting and notifications") {
                Text("Scan the connection QR on the app’s website and check its source before allowing access. If a code expires, start a new connection on that website.")
                Text("If notifications are disabled, open Inbox to review waiting requests. Notification permission can be changed in iPhone Settings.")
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Help & contact").navigationBarTitleDisplayMode(.inline)
    }
}

struct PrivacyView: View {
    var body: some View {
        Form {
            Section("Who operates Keyala") {
                Text("Keyala is an experimental personal project operated by Joseph Chen. I am actively developing and testing it, but cannot promise uninterrupted service or immediate support. Contact support@keyala.io with questions.")
            }
            Section("Your keys") {
                Text("Provider keys are sent to your selected Keyala server and encrypted there. Apps receive scoped permission tokens, never your original key. The server decrypts a key to forward an allowed request; its operator must still be trusted.")
            }
            Section("Requests and history") {
                Text("Keyala stores request contents, provider responses, timestamps and usage-derived costs so you can inspect them later. Approved request contents are sent to the selected provider, and the calling app receives the response. That app may keep its own copy.")
                Text("When OpenRouter routing is enabled, requests go through OpenRouter and its downstream providers and use OpenRouter credits.")
                Text("Treat prompts and responses as account data. Avoid including information you do not want the selected provider or calling app to receive.")
            }
            Section("Privacy and data retention") {
                Text("Requests and responses (the prompt, the reply, timestamps, model and computed cost) are stored so you can review them in the app. They are stored encrypted, and the prompt and reply are deleted 30 days after you decide on the request (or earlier if you delete your account). The exception is a request whose outcome is uncertain (the provider may or may not have received it): its content is kept until that is resolved or you delete your account. Cost, model and timestamps stay so the history and totals still add up.")
                Text("Text-to-speech isn't supported yet. Coming later.")
                Text("Records kept with your account, so you can tell who allowed each call and how it ended: how it was decided (on your phone, by a policy you set, by expiry or by revoking), a random id of the signed-in session that decided it (not your device or your identity), when it was sent, the provider's status code and request id, and why an outcome is uncertain. They stay until you delete your account. For an agent connection, the name the agent gave itself is stored and shown as self-reported.")
                Text("Counts of calls refused before a request was recorded (reason, provider, model, hour) are kept 30 days; the app shows the totals for your own connections. A calibration log of estimated against reported cost (provider, model, size, UTC day; no account, connection or request id) is kept 13 months.")
                Text("Server logs list each HTTP request's route, status and duration, and errors as fixed reason codes. They never contain keys, prompts, replies, emails, account ids or IP addresses, and the hosting service keeps them for a limited time (about 7 days).")
                Text("Data goes to: the provider you chose (your key and the request), the app that made the request (the response), the hosting service this server runs on and its network edge (Cloudflare), which carry the traffic and supply your country code, and Apple or Google to deliver notifications to your phone. Your sign-in identity comes from Apple, Google, a passkey or the operator's own login.")
                Text("Developer reports are aggregates only (counts, cost, model, country code). They never include prompts, responses, keys or personal identifiers.")
            }
            Section("Control and support") {
                Text("Remove a provider key in Keys or disconnect an app in Apps. Removing a key does not delete your provider account or cancel a provider subscription. Already-sent requests cannot be recalled.")
                Text("Delete your Keyala account in Settings > Account. You must confirm and verify your identity again. Stored keys, permissions and request history are removed from the live service. Older backups may retain data until they expire; deletion records must be replayed before a restored database is used.")
                Text("The beta does not add advertising trackers or third-party analytics SDKs. Apple and hosting providers may process service and diagnostic data under their own policies.")
                Link("Privacy questions", destination: SupportContact.mailURL)
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Privacy & data").navigationBarTitleDisplayMode(.inline)
    }
}

struct FirstUseGuideView: View {
    @Environment(\.dismiss) private var dismiss
    var onFinish: (() -> Void)? = nil
    @State private var step = 0
    private let titles = ["Your keys, your decision", "Choose a provider account", "Connect, review, stay in control"]
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack(spacing: 16) {
                    Image("BrandMark").resizable().scaledToFit().frame(width: 44, height: 44).accessibilityHidden(true)
                    LanguagePicker()
                }
                Text("Getting started").font(.subheadline).foregroundStyle(KeyalaStyle.teal)
                HStack { ForEach(0..<3) { index in Capsule().fill(index == step ? KeyalaStyle.teal : KeyalaStyle.line).frame(height: 4) } }.accessibilityHidden(true)
                Text(LocalizedStringKey(titles[step])).font(.title.bold()).fixedSize(horizontal: false, vertical: true)
                if step == 0 {
                    Text("An experimental personal project by Joseph Chen, built with care. The beta is free; provider usage is billed separately.")
                    Text("Your selected Keyala server stores encrypted keys and decrypts them to forward approved requests. You must trust its operator. Apps get permission tokens, not your original key.")
                    NavigationLink("Read privacy & data") { PrivacyView() }
                } else if step == 1 {
                    Text("After signing in, open Keys. Connect OpenRouter with its authorization screen, or add an OpenAI or Anthropic API key from your phone or computer.")
                    Text("OpenRouter has its own credits. ChatGPT and Claude subscriptions do not include OpenAI or Anthropic API credits. Adding a key does not add a balance.")
                    Text("Start with a separate provider key and a small provider-side spending limit where available.")
                } else {
                    Text("Start connecting from a supported app’s website. Scan its QR, check the source, then review the actual request and estimated cost before allowing one call.")
                    Text("Notifications are optional. Open Inbox to check waiting requests, Activity to inspect results, and Apps to revoke access. Settings > Account has account deletion and security controls.")
                    Text("If a request is uncertain, check the original request and provider usage before starting another. It may already have run.")
                }
                HStack {
                    if step > 0 { Button("Back") { step -= 1 }.buttonStyle(.bordered) }
                    Spacer()
                    Button {
                        if step < 2 { step += 1 } else { if let onFinish { onFinish() } else { dismiss() } }
                    } label: { Text(LocalizedStringKey(step == 2 ? "Get started" : "Next")) }.buttonStyle(.borderedProminent)
                }.padding(.top, 12)
            }.padding(20)
        }.id(step).background(KeyalaStyle.navy.ignoresSafeArea()).foregroundStyle(KeyalaStyle.cream)
            .navigationBarTitleDisplayMode(.inline)
    }
}

struct DeleteAccountView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @State private var confirmation = ""
    @State private var password = ""
    @State private var appleReauthGeneration: Int?
    var body: some View {
        Form {
            Section("What will be deleted") {
                Text("Your Keyala account, stored provider keys, app permissions, sessions, and request and response history will be permanently removed from this server.")
                Text("Provider accounts, subscriptions and data already received by providers or apps are separate. Backups can retain older copies until expiration; deletion records must be applied before a restore is served.")
                Text("If a provider request is being sent, wait for it to finish and try deletion again. Deletion cannot recall a request already sent.")
            }
            Section("Confirm account deletion") {
                TextField("Type DELETE to confirm", text: $confirmation).textInputAutocapitalization(.characters).autocorrectionDisabled()
                if store.account?.authProvider == "apple" {
                    Text("Continue with Apple to verify the same account again. Completing verification deletes your Keyala account.").font(.footnote)
                    SignInWithAppleButton(.continue, onRequest: { request in
                        appleReauthGeneration = store.contextGeneration
                        request.requestedScopes = []
                    }, onCompletion: deleteWithApple)
                        .signInWithAppleButtonStyle(colorScheme == .dark ? .white : .black).frame(height: 46)
                        .disabled(confirmation != "DELETE" || store.busy)
                } else if store.account?.authProvider == "google" {
                    Text("Verify the same Google account again to permanently delete this Keyala account.").font(.footnote)
                    GoogleAuthenticationButton(title: "Verify with Google and delete") { Task { await store.deleteWithGoogle() } }
                        .disabled(confirmation != "DELETE" || store.busy || store.authenticationMethods?.google != true)
                } else if store.account?.authProvider == "password" {
                    SecureField("Account password", text: $password).textContentType(.password)
                    Button("Permanently delete account", role: .destructive) {
                        let value = password; password = ""
                        Task { await store.deleteAccount(AccountDeletionRequest(password: value)) }
                    }.disabled(confirmation != "DELETE" || password.isEmpty || store.busy)
                } else if store.account?.authProvider == "dev", store.developerOptions {
                    Button("Permanently delete account", role: .destructive) {
                        let email = store.account?.email
                        Task { await store.deleteAccount(AccountDeletionRequest(email: email)) }
                    }.disabled(confirmation != "DELETE" || store.busy)
                } else {
                    Text("Sign in again to confirm your account type before deleting it. If this server has not been updated, contact support.")
                    Link("Contact support", destination: SupportContact.mailURL)
                }
                if !store.passkeys.isEmpty, store.authenticationMethods?.passkeys == true {
                    Button("Verify with passkey and delete", role: .destructive) { Task { await store.deleteWithPasskey() } }
                        .disabled(confirmation != "DELETE" || store.busy)
                }
                if store.busy { ProgressView("Verifying account…") }
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Delete account").navigationBarTitleDisplayMode(.inline)
            .task(id: store.contextGeneration) {
                await store.loadAuthenticationMethods()
                if store.authenticationMethods?.passkeys == true { await store.loadPasskeys() }
            }
            .onChange(of: store.account?.id) { _, id in if id == nil { dismiss() } }
    }
    private func deleteWithApple(_ result: Result<ASAuthorization, Error>) {
        do {
            let authorization = try result.get()
            guard appleReauthGeneration == store.contextGeneration else { return }
            appleReauthGeneration = nil
            guard confirmation == "DELETE", let credential = authorization.credential as? ASAuthorizationAppleIDCredential,
                  let token = credential.identityToken.flatMap({ String(data: $0, encoding: .utf8) }) else { throw APIError.invalidResponse }
            let code = credential.authorizationCode.flatMap { String(data: $0, encoding: .utf8) }
            Task { await store.deleteAccount(AccountDeletionRequest(idToken: token, authorizationCode: code)) }
        } catch {
            if (error as? ASAuthorizationError)?.code == .canceled { return }
            store.errorMessage = error.localizedDescription; store.showError = true
        }
    }
}


struct WebLoginApprovalView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    let id: String
    @State private var preview: WebLoginPreview?
    @State private var error: String?
    @State private var deciding = false
    @State private var action: Task<Void, Never>?
    @State private var now = Date()
    private let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()
    var body: some View {
        Group {
            if store.account == nil { AccountView() }
            else {
                Form {
                    Section {
                        Label("Sign in on the web", systemImage: "desktopcomputer").font(.title2.bold())
                        Text("Only approve if you just opened Keyala in your own browser and scanned its sign-in QR. A QR sent by someone else can sign them into your account.")
                        LabeledContent("Keyala server", value: store.serverHost)
                    }
                    if let preview {
                        Section("Review browser") {
                            LabeledContent("Browser", value: preview.browser ?? "Unknown")
                            LabeledContent("Country", value: preview.country ?? "Unknown")
                            LabeledContent("Created", value: preview.createdAt)
                            LabeledContent("Expires", value: preview.expiresAt)
                            Text("Browser details are hints, not verified identity.").font(.footnote)
                            Text("The web console can view your keys’ last four characters, connected apps and request history, and manage your developer apps. Key changes and spending approvals stay on your phone.").font(.footnote)
                            if preview.isPending(at: now) {
                                Button("Approve web sign-in") { decide(true) }.disabled(deciding)
                                Button("Deny web sign-in", role: .destructive) { decide(false) }.disabled(deciding)
                            } else { Text("This sign-in is no longer pending. Start again in your browser.") }
                        }
                    } else if error == nil { ProgressView("Loading sign-in…") }
                    if deciding { ProgressView() }
                    if let error { Section { Text(error).foregroundStyle(KeyalaStyle.warning); Button("Refresh") { preview = nil; self.error = nil; load() }.disabled(deciding) } }
                }.scrollContentBackground(.hidden)
            }
        }.background(KeyalaStyle.navy).localizedNavigationTitle("Web sign-in")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() }.disabled(deciding) } }
            .task(id: "\(store.contextGeneration):\(store.account?.id ?? "")") { preview = nil; error = nil; load() }
            .onReceive(timer) { now = $0 }
            .onDisappear { action?.cancel() }
    }
    private func load() {
        action?.cancel()
        action = Task {
            do { let value = try await store.webLoginPreview(id: id); guard !Task.isCancelled else { return }; preview = value }
            catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }
    private func decide(_ approve: Bool) {
        deciding = true; error = nil
        action = Task {
            defer { deciding = false }
            do { try await store.decideWebLogin(id: id, approve: approve); guard !Task.isCancelled else { return }; dismiss() }
            catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }
}

struct WebPasswordView: View {
    @EnvironmentObject private var store: AppStore
    @State private var password = ""
    @State private var confirmation = ""
    @State private var busy = false
    @State private var remove = false
    @State private var hasPassword: Bool?
    @State private var message: String?
    @State private var action: Task<Void, Never>?
    var body: some View {
        Form {
            Section {
                Text("Sign in to the web console with your account email and a separate password. Your Apple Account password stays with Apple.")
                LabeledContent("Username", value: store.account?.email ?? "")
                Text("Use at least 8 characters. Scan the web sign-in QR instead if you prefer not to set a password.").font(.footnote)
            }
            Section("Web password") {
                SecureField("New web password", text: $password).textContentType(.newPassword)
                SecureField("Confirm web password", text: $confirmation).textContentType(.newPassword)
                Button(hasPassword == true ? "Reset web password" : "Save web password") { update(password) }.disabled(busy || !(8...200).contains(password.unicodeScalars.count) || password != confirmation)
                Button("Remove web password", role: .destructive) { remove = true }.disabled(busy)
                if let problem { Text(problem).font(.footnote).foregroundStyle(.red) }
                if hasPassword == true { Text("Resetting signs you out of every web session.").font(.footnote) }
                if busy { ProgressView() }
                if let message { Text(message).font(.footnote) }
            }.disabled(store.account == nil || store.demoMode)
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Web password")
            .confirmationDialog("Remove web password?", isPresented: $remove) {
                Button("Remove web password", role: .destructive) { update(nil) }
            } message: { Text("You can still sign in by scanning the web sign-in QR with Keyala.") }
            .onChange(of: store.contextGeneration) { _, _ in action?.cancel(); password = ""; confirmation = ""; message = nil }
            .onDisappear { action?.cancel(); password = ""; confirmation = "" }
            .task(id: store.contextGeneration) { hasPassword = await store.hasWebPassword() }
    }
    /// What is wrong while typing; length counts Unicode scalars like the server, any character is allowed.
    private var problem: LocalizedStringKey? {
        let count = password.unicodeScalars.count
        if password.isEmpty { return nil }
        if count < 8 { return "Use at least 8 characters." }
        if count > 200 { return "Use 200 characters or fewer." }
        if !confirmation.isEmpty && confirmation != password { return "Passwords don’t match." }
        return nil
    }
    private func update(_ value: String?) {
        busy = true; message = nil; password = ""; confirmation = ""
        action = Task {
            defer { busy = false }
            do { try await store.setWebPassword(value); guard !Task.isCancelled else { return }; hasPassword = value != nil; message = localized(value == nil ? "Web password removed." : "Web password saved.") }
            catch { if !Task.isCancelled { message = error.localizedDescription } }
        }
    }
}

struct WebSignInHelpView: View {
    @EnvironmentObject private var store: AppStore
    @State private var link = ""
    var body: some View {
        Form {
            Section("On your computer") {
                if let url = URL(string: store.serverURL)?.appendingPathComponent("console") {
                    Text(url.absoluteString).textSelection(.enabled)
                    ShareLink(item: url) { Text("Send console link") }
                }
                Text("Choose phone sign-in. Scan the QR using your iPhone Camera or Keyala’s QR scanner, then review and approve the browser.")
            }
            Section("Can’t scan? Paste the sign-in link") {
                TextField("https://app.keyala.io/login/…", text: $link).textInputAutocapitalization(.never).autocorrectionDisabled().keyboardType(.URL)
                Button("Review web sign-in") { _ = store.acceptWebLogin(link) }.disabled(WebLoginLink.id(from: link) == nil)
            }
        }.scrollContentBackground(.hidden).background(KeyalaStyle.navy).localizedNavigationTitle("Web sign-in")
    }
}
