import Foundation

@main enum R6NoticeChecks {
    @MainActor static func main() {
        let suite = "keyala-r6-check-" + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = AppStore(defaults: defaults)
        store.showPersistent("Unverified key", area: .keys)
        precondition(store.infoArea == .keys)
        store.infoMessage = nil
        precondition(store.infoArea == nil)
        store.infoMessage = "Push registration unavailable"
        precondition(store.infoArea == nil && store.infoMessage != nil)
        store.showPersistent("Account status", area: .account)
        precondition(store.infoArea == .account)
        store.infoMessage = "Demo key status"
        precondition(store.infoArea == nil)
        store.showSuccess("Key saved.")
        let first = store.successNotice!.id
        store.showSuccess("Key saved.")
        precondition(store.successNotice?.id != first)
        precondition(store.infoMessage == "Demo key status")
        print("R6 notice lifecycle checks passed")
    }
}
