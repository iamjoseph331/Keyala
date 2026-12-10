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
                        Image(systemName: item.systemImage).font(.title3)
                            .frame(width: 52, height: 52)
                            .background(KeyalaStyle.panel, in: Circle())
                            .overlay(Circle().stroke(KeyalaStyle.line))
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
