import SwiftUI
import MessageUI

struct SupportReport: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var composing = false
    @State private var mailFailed = false
    let context: ReportContext
    @State private var steps = ""
    @State private var expected = ""
    @State private var actual = ""
    @State private var details = false
    @State private var includeID = false
    @State private var snapshot = ""
    @State private var notice: String?

    private var report: String {
        let notes = [("Steps to reproduce", steps), ("Expected result", expected), ("Actual result", actual)]
            .filter { !$0.1.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
            .map { localized($0.0) + "\n" + $0.1 }.joined(separator: "\n\n")
        return context.body(notes: notes, diagnostics: details ? snapshot : nil, includeID: includeID)
    }

    var body: some View {
        Form {
            Section {
                Text("Leave out keys, passwords, codes, QR images, private conversations and personal details.").font(.footnote)
                field("Steps to reproduce", text: $steps)
                field("Expected result", text: $expected)
                field("Actual result", text: $actual)
            }
            Section {
                Toggle("Include diagnostics", isOn: $details)
                Text("App version, device, language, time, environment and error category only. No activity logs.").font(.footnote)
                if context.requestID != nil { Toggle("Include request ID", isOn: $includeID) }
            }
            Section("Report preview") {
                Text(verbatim: SupportContact.email)
                if !report.isEmpty { Text(verbatim: report).textSelection(.enabled) }
                Text("Optional screenshot: hide sensitive details first, then attach and review it in your email app. Remove large images if sending fails.").font(.footnote)
                Button("Open email draft") {
                    if MFMailComposeViewController.canSendMail() { composing = true }
                    else { unavailable() }
                }.disabled(report.isEmpty)
                Text("Offline or no email app? Copy the report and address to send later.").font(.footnote)
                Button("Copy report") { copy(report) }.disabled(report.isEmpty)
                Button("Copy email address") { copy(SupportContact.email) }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .localizedNavigationTitle("Report a problem")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        .alert(Text(verbatim: notice ?? ""), isPresented: Binding(get: { notice != nil }, set: { if !$0 { notice = nil } })) {
            Button("OK") {}
        }
        .interactiveDismissDisabled(!steps.isEmpty || !expected.isEmpty || !actual.isEmpty)
        .sheet(isPresented: $composing, onDismiss: {
            if mailFailed { mailFailed = false; unavailable() }
        }) {
            ReportMail(bodyText: report) { failed in
                mailFailed = failed
                composing = false
            }
        }
        .onAppear {
            guard snapshot.isEmpty else { return }
            var info = utsname()
            uname(&info)
            let model = withUnsafeBytes(of: info.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
            snapshot = context.diagnostics(server: store.serverURL, demo: store.demoMode,
                                           device: "iOS " + UIDevice.current.systemVersion + " / " + model, date: .now)
        }
    }

    private func field(_ title: LocalizedStringKey, text: Binding<String>) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.subheadline.bold()).accessibilityHidden(true)
            TextField("", text: text, axis: .vertical)
                .accessibilityLabel(Text(title))
                .textFieldStyle(.roundedBorder)
        }
    }

    private func copy(_ value: String) {
        UIPasteboard.general.setItems([["public.utf8-plain-text": value]], options: [.localOnly: true])
        notice = localized("Copied")
    }

    private func unavailable() { notice = localized("Could not open email. Copy the report and address instead.") }
}

// Keep the report out of URL handlers and avoid mailto length limits.
private struct ReportMail: UIViewControllerRepresentable {
    let bodyText: String
    let finish: (Bool) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(finish) }
    func makeUIViewController(context: Context) -> MFMailComposeViewController {
        let mail = MFMailComposeViewController()
        mail.mailComposeDelegate = context.coordinator
        mail.setToRecipients([SupportContact.email])
        mail.setSubject("Keyala support")
        mail.setMessageBody(bodyText, isHTML: false)
        return mail
    }
    func updateUIViewController(_ mail: MFMailComposeViewController, context: Context) {}

    final class Coordinator: NSObject, MFMailComposeViewControllerDelegate {
        let finish: (Bool) -> Void
        init(_ finish: @escaping (Bool) -> Void) { self.finish = finish }
        func mailComposeController(_ controller: MFMailComposeViewController,
                                   didFinishWith result: MFMailComposeResult, error: Error?) {
            finish(result == .failed || error != nil)
        }
    }
}
