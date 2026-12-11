import Foundation

/// Run only against an isolated loopback backend with vendor mock mode enabled.
@main struct UsageConnectionsIntegrationChecks {
    static func main() async throws {
        let base = CommandLine.arguments.dropFirst().first ?? "http://127.0.0.1:8142"
        guard let url = URL(string: base), url.scheme == "http", url.host == "127.0.0.1",
              url.user == nil, url.password == nil else { fatalError("Loopback mock only") }
        let api = APIClient(baseURL: base, allowLocalHTTP: true, token: nil)
        let email = "key42-" + UUID().uuidString + "@example.com"
        api.token = try await api.devLogin(email: email).sessionToken
        do {
            try await check(api)
        } catch {
            _ = try? await api.deleteAccount(AccountDeletionRequest(email: email))
            throw error
        }
        _ = try await api.deleteAccount(AccountDeletionRequest(email: email))
        print("KEYALA-42 native integration passed: consent, two provider scopes and units, rotation, disconnect, key removal, account cleanup")
    }

    private static func check(_ api: APIClient) async throws {
        let voiceProvider = Provider(rawValue: "elevenlabs")
        let registry = try await api.providers()
        let elevenLabs = registry.first { $0.provider == voiceProvider }
        precondition(Set(elevenLabs?.capabilities ?? []) == ["key_check", "usage_connection"])
        precondition(registry.first { $0.provider == .openRouter }?.capabilities.contains("usage_connection") == true)
        let router = try await api.addKey(provider: .openRouter, value: "sk-or-v1-" + String(repeating: "a", count: 64), label: "Local router fixture")
        let voice = try await api.addKey(provider: voiceProvider, value: "sk_" + String(repeating: "b", count: 48), label: "Local voice fixture")
        let routerConnection = try await api.enableUsageConnection(keyID: router.id)
        let voiceConnection = try await api.enableUsageConnection(keyID: voice.id)
        precondition(routerConnection.latest == nil && voiceConnection.latest == nil)
        precondition(routerConnection.scope == .key && voiceConnection.scope == .account)
        let firstList = try await api.usageConnections()
        precondition(Set(firstList.map(\.id)) == [routerConnection.id, voiceConnection.id])
        let routerReading = try await api.syncUsageConnection(id: routerConnection.id)
        let voiceReading = try await api.syncUsageConnection(id: voiceConnection.id)
        precondition(routerReading.latest?.unit == .usd && routerReading.latest?.source == "openrouter:key")
        precondition(voiceReading.latest?.unit == .characters && voiceReading.latest?.source == "elevenlabs:subscription")
        let rotated = try await api.replaceKey(id: router.id, secret: "sk-or-v1-" + String(repeating: "c", count: 64))
        precondition(rotated.id == router.id && rotated.keyVersion == router.keyVersion + 1)
        let afterRotation = try await api.usageConnections()
        guard let after = afterRotation.first(where: { $0.id == routerConnection.id }) else { fatalError("Rotation removed the connection") }
        precondition(after.latest == nil)
        try await api.disconnectUsageConnection(id: voiceConnection.id)
        let keys = try await api.keys()
        precondition(keys.contains { $0.id == voice.id })
        try await api.deleteKey(id: router.id)
        let afterRemoval = try await api.usageConnections()
        precondition(afterRemoval.isEmpty)
    }
}
