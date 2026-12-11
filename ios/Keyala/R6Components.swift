import SwiftUI

struct R6PageTitle: View {
    let title: String
    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(LocalizedStringKey(title)).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
            ModeBanner()
        }.frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 4)
    }
}

struct ProviderMark: View {
    let provider: Provider
    var size: CGFloat = 24
    var body: some View {
        Group {
            if ["openai", "anthropic", "openrouter", "elevenlabs", "gemini"].contains(provider.rawValue) {
                Image("Provider-" + provider.rawValue).resizable().scaledToFit()
            } else {
                Image(systemName: "key.horizontal").resizable().scaledToFit().padding(4)
            }
        }.frame(width: size, height: size).accessibilityHidden(true)
    }
}

struct R6Action: Identifiable {
    let id: String
    let title: String
    let systemImage: String
    let action: () -> Void
}

struct R6FloatingMenu: ViewModifier {
    let actions: [R6Action]
    @State private var expanded = false
    func body(content: Content) -> some View {
        content
            .environment(\.r6PageSwipeEnabled, !expanded)
            .accessibilityHidden(expanded)
            .safeAreaInset(edge: .bottom) { Color.clear.frame(height: actions.isEmpty ? 0 : 78).accessibilityHidden(true) }
            .overlay {
                ZStack(alignment: .bottomTrailing) {
                    if expanded {
                        Color.black.opacity(0.45).ignoresSafeArea()
                            .onTapGesture { expanded = false }.accessibilityHidden(true)
                    }
                    if !actions.isEmpty { R6FloatingActions(actions: actions, expanded: $expanded) }
                }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
            }
            .onDisappear { expanded = false }
            .onChange(of: actions.map(\.id)) { _, _ in expanded = false }
    }
}

struct R6FloatingActions: View {
    let actions: [R6Action]
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Binding var expanded: Bool
    @AccessibilityFocusState private var focused: String?
    var body: some View {
        VStack(alignment: .trailing, spacing: 12) {
            if expanded {
                ForEach(actions) { item in
                    Button {
                        expanded = false
                        focused = "add"
                        item.action()
                    } label: {
                        HStack(spacing: 12) {
                            Text(LocalizedStringKey(item.title))
                                .font(.subheadline.weight(.semibold))
                                .multilineTextAlignment(.trailing)
                                .fixedSize(horizontal: false, vertical: true)
                            Image(systemName: item.systemImage).font(.title3)
                                .frame(width: 28, height: 28)
                                .accessibilityHidden(true)
                        }
                        .padding(.horizontal, 16).padding(.vertical, 12)
                        .frame(minHeight: 52)
                        .background(KeyalaStyle.panel, in: RoundedRectangle(cornerRadius: 20))
                        .overlay(RoundedRectangle(cornerRadius: 20).stroke(KeyalaStyle.line))
                    }
                    .accessibilityLabel(Text(LocalizedStringKey(item.title)))
                    .help(Text(LocalizedStringKey(item.title)))
                    .accessibilityFocused($focused, equals: item.id)
                }
            }
            Button {
                if reduceMotion { expanded.toggle() }
                else { withAnimation(.easeInOut(duration: 0.18)) { expanded.toggle() } }
                focused = expanded ? actions.first?.id : "add"
            } label: {
                Image(systemName: expanded ? "xmark" : "plus").font(.title2.weight(.medium))
                    .frame(width: 56, height: 56)
                    .foregroundStyle(KeyalaStyle.buttonText)
                    .background(KeyalaStyle.teal, in: Circle())
            }
            .accessibilityLabel(expanded ? Text("Close actions") : Text("Add"))
            .accessibilityValue(expanded ? Text("Expanded") : Text("Collapsed"))
            .accessibilityFocused($focused, equals: "add")
        }
        .buttonStyle(.plain)
        .foregroundStyle(KeyalaStyle.cream)
        .padding(.trailing, 20).padding(.bottom, 12).padding(.top, 8)
        .accessibilityAction(.escape) { expanded = false; focused = "add" }
    }
}

struct R6SuccessToast: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        Group {
            if let notice = store.successNotice {
                Text(notice.message).font(.subheadline)
                    .lineLimit(1).minimumScaleFactor(0.8)
                    .padding(.horizontal, 16).padding(.vertical, 12)
                    .background(.regularMaterial, in: Capsule())
                    .padding(12).allowsHitTesting(false)
                    .accessibilityAddTraits(.updatesFrequently)
                    .task(id: notice.id) {
                        UIAccessibility.post(notification: .announcement, argument: notice.message)
                        do { try await Task.sleep(for: .milliseconds(2500)) } catch { return }
                        guard store.successNotice?.id == notice.id else { return }
                        store.successNotice = nil
                    }
                    .transition(reduceMotion ? .opacity : .move(edge: .top).combined(with: .opacity))
            }
        }
    }
}

// Apply to the main page content, before its sheets, destinations and floating menu.
struct R6PageSwipe: ViewModifier {
    let tab: Int
    var enabled = true
    @Environment(\.r6PageSwipeEnabled) private var menuAllowsPaging
    @State private var visible = false
    @State private var reservedAreas: [CGRect] = []
    func body(content: Content) -> some View {
        content
            .onPreferenceChange(R6SwipeReservedFrames.self) { reservedAreas = $0 }
            .background(R6SwipeRecognizer(tab: tab, enabled: enabled && visible && menuAllowsPaging, reservedAreas: reservedAreas))
            .onAppear { visible = true }
            .onDisappear { visible = false }
    }
}

// A directional UIKit recognizer cancels row taps during paging but leaves vertical scrolling alone.
private struct R6SwipeRecognizer: UIViewRepresentable {
    let tab: Int
    let enabled: Bool
    let reservedAreas: [CGRect]
    func makeUIView(context: Context) -> SwipeView { SwipeView() }
    func updateUIView(_ view: SwipeView, context: Context) {
        view.tab = tab; view.enabled = enabled; view.reservedAreas = reservedAreas
    }
    static func dismantleUIView(_ view: SwipeView, coordinator: ()) { view.detach() }

    final class SwipeView: UIView, UIGestureRecognizerDelegate {
        var tab = 0
        var enabled = false {
            didSet { swipes.forEach { $0.isEnabled = enabled } }
        }
        var reservedAreas: [CGRect] = []
        private weak var installedWindow: UIWindow?
        private var swipes: [UISwipeGestureRecognizer] = []
        override func didMoveToWindow() {
            super.didMoveToWindow()
            detach()
            guard let window else { return }
            installedWindow = window
            for direction: UISwipeGestureRecognizer.Direction in [.left, .right] {
                let swipe = UISwipeGestureRecognizer(target: self, action: #selector(swiped))
                swipe.direction = direction; swipe.delegate = self
                swipe.isEnabled = enabled
                swipe.cancelsTouchesInView = true
                window.addGestureRecognizer(swipe)
                swipes.append(swipe)
            }
        }
        func detach() {
            for swipe in swipes { installedWindow?.removeGestureRecognizer(swipe) }
            swipes = []; installedWindow = nil
        }
        func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            guard enabled, window != nil, bounds.contains(touch.location(in: self)),
                  !reservedAreas.contains(where: { $0.contains(touch.location(in: nil)) }) else { return false }
            var responder: UIResponder? = self
            while let current = responder {
                if let controller = current as? UIViewController, controller.presentedViewController != nil { return false }
                responder = current.next
            }
            return true
        }
        func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            other is UITapGestureRecognizer || other is UIPanGestureRecognizer
        }
        @objc private func swiped(_ gesture: UISwipeGestureRecognizer) {
            guard enabled, let destination = MainTabSwipe.destination(
                from: tab, horizontal: gesture.direction == .left ? -120 : 120, vertical: 0
            ) else { return }
            NotificationCenter.default.post(name: .keyalaSwitchTab, object: destination)
        }
    }
}

extension Notification.Name {
    static let keyalaSwitchTab = Notification.Name("keyalaSwitchTab")
}

private struct R6SwipeReservedFrames: PreferenceKey {
    static let defaultValue: [CGRect] = []
    static func reduce(value: inout [CGRect], nextValue: () -> [CGRect]) { value += nextValue() }
}

// Keep segmented controls and Inbox row actions independent from page navigation.
struct R6SwipeReservedArea: ViewModifier {
    var enabled = true
    func body(content: Content) -> some View {
        content.background {
            if enabled {
                GeometryReader { proxy in
                    Color.clear.preference(key: R6SwipeReservedFrames.self, value: [proxy.frame(in: .global)])
                }
            }
        }
    }
}

private struct R6PageSwipeEnabled: EnvironmentKey {
    static let defaultValue = true
}
private extension EnvironmentValues {
    var r6PageSwipeEnabled: Bool {
        get { self[R6PageSwipeEnabled.self] }
        set { self[R6PageSwipeEnabled.self] = newValue }
    }
}
