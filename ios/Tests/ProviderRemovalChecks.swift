import Foundation

@main enum ProviderRemovalChecks {
    @MainActor static func main() async throws {
        let suite = "provider-removal-" + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = AppStore(defaults: defaults)
        store.demoMode = true
        let first = KeyRecord(id: "first", provider: .openAI, label: "First", lastFour: "fake")
        let second = KeyRecord(id: "second", provider: .openAI, label: "Second", lastFour: "fake")
        let other = KeyRecord(id: "other", provider: .anthropic, label: "Other", lastFour: "fake")
        store.keys = [first, second, other]
        let selection = ProviderRemoval(provider: .openAI, keys: [first, second], generation: store.contextGeneration)
        try await store.removeProviderKeys(selection)
        precondition(store.keys.map(\.id) == ["other"])
        // Retrying after an uncertain response must tolerate keys already removed.
        try await store.removeProviderKeys(selection)
        precondition(store.keys.map(\.id) == ["other"])
        store.keys = [first, second, other]
        let stale = ProviderRemoval(provider: .openAI, keys: [first], generation: store.contextGeneration)
        do { try await store.removeProviderKeys(stale); preconditionFailure("New key must require review") }
        catch ProviderRemovalError.keysChanged {}
        precondition(store.keys.count == 3)
        let empty = ProviderRemoval(provider: .openAI, keys: [], generation: store.contextGeneration)
        do { try await store.removeProviderKeys(empty); preconditionFailure("Cannot hide known keys") }
        catch ProviderRemovalError.keysChanged {}
        let wrongAccount = ProviderRemoval(provider: .openAI, keys: [first, second], generation: store.contextGeneration + 1)
        do { try await store.removeProviderKeys(wrongAccount); preconditionFailure("Context must match") }
        catch is CancellationError {}
        precondition(store.keys.count == 3)
        store.demoMode = false
        do { try await store.removeProviderKeys(selection); preconditionFailure("No session must not delete") }
        catch APIError.missingSession {}
        precondition(store.keys.count == 3)
        print("Provider removal store checks passed")
    }
}
