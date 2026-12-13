import Foundation

@main enum R6PresentationChecks {
    static func main() throws {
        precondition(UsageDisplayMode.money.title == "Cost (USD)")
        precondition(UsageDisplayMode.usage.title == "Tokens used")
        var list = ProviderWatchlist()
        precondition(list.visible(keyVendors: []) == ["openai", "anthropic", "openrouter"])
        list.hide("anthropic", keyVendors: [])
        precondition(!list.visible(keyVendors: []).contains("anthropic"))
        precondition(list.visible(keyVendors: ["anthropic"]).contains("anthropic"))
        list.hide("openai", keyVendors: ["openai"])
        precondition(list.visible(keyVendors: []).contains("openai"))
        list.add("elevenlabs")
        list.add("elevenlabs")
        precondition(list.visible(keyVendors: []).filter { $0 == "elevenlabs" }.count == 1)
        list.move("elevenlabs", by: -1, keyVendors: [])
        precondition(list.visible(keyVendors: []).suffix(2) == ["elevenlabs", "openrouter"])
        let roundTrip = try JSONDecoder().decode(ProviderWatchlist.self, from: JSONEncoder().encode(list))
        precondition(roundTrip == list)
        precondition(!list.visible(keyVendors: []).contains("gemini"))
        precondition(list.visible(keyVendors: ["gemini"]).contains("gemini"))

        precondition(R6UsageAmount(nil).micro == nil)
        precondition(R6UsageAmount(UsageStats()).micro == 0)
        var usage = UsageStats(); usage.requests = 3; usage.completed = 1; usage.unmetered = 1
        precondition(R6UsageAmount(usage).micro == nil && R6UsageAmount(usage).partial)
        usage.costMicro = 0
        precondition(R6UsageAmount(usage).micro == 0 && R6UsageAmount(usage).partial)
        usage.costMicro = 12_300
        precondition(R6UsageAmount(usage).micro == 12_300)

        // KEYALA-34: the displayed number and chart use the same reported values.
        precondition(UsageDisplayMode.money.amount(nil) == nil)
        precondition(UsageDisplayMode.usage.amount(nil) == nil)
        precondition(UsageDisplayMode.usage.amount(UsageStats()) == nil)
        usage.inputTokens = 100; usage.outputTokens = 50
        precondition(UsageDisplayMode.usage.amount(usage) == 150)
        precondition(UsageDisplayMode.usage.chartValue(usage) == 150)
        precondition(UsageDisplayMode.money.chartValue(usage) == 0.0123)
        precondition(UsageDisplayMode.usage.isPartial(usage))
        usage.unmetered = 0; usage.uncertain = 0
        precondition(!UsageDisplayMode.usage.isPartial(usage))
        usage.outputTokens = nil
        precondition(UsageDisplayMode.usage.amount(usage) == nil)
        precondition(UsageDisplayMode.usage.chartValue(usage) == nil)
        precondition(UsageDisplayMode.usage.isPartial(usage))
        precondition(UsageDisplayMode.money.amount(usage) == 12_300)
        usage.inputTokens = nil; usage.outputTokens = 50
        precondition(UsageDisplayMode.usage.amount(usage) == nil)
        usage.inputTokens = 0; usage.outputTokens = 0
        precondition(UsageDisplayMode.usage.amount(usage) == 0)
        precondition(UsageDisplayMode.usage.chartValue(usage) == 0)
        usage.inputTokens = 9_000_000_000; usage.outputTokens = 1_000_000_000
        precondition(UsageDisplayMode.usage.amount(usage) == 10_000_000_000)
        usage.inputTokens = Int64.max; usage.outputTokens = 1
        precondition(UsageDisplayMode.usage.amount(usage) == nil)
        usage.inputTokens = -1; usage.outputTokens = 1
        precondition(UsageDisplayMode.usage.amount(usage) == nil)
        usage.inputTokens = 100; usage.outputTokens = 20; usage.uncertain = 1
        precondition(UsageDisplayMode.usage.isPartial(usage))
        let firstVendor = usage
        usage.inputTokens = 40; usage.outputTokens = 10
        let total = [firstVendor, usage].compactMap { UsageDisplayMode.usage.amount($0) }.reduce(0, +)
        precondition(total == 170)
        // Only a display preference persists; account data is never stored with it.
        let suite = "KEYALA34-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set(UsageDisplayMode.usage.rawValue, forKey: UsageDisplayMode.storageKey)
        precondition(UsageDisplayMode(rawValue: UserDefaults(suiteName: suite)!.string(forKey: UsageDisplayMode.storageKey)!) == .usage)
        precondition(UsageDisplayMode.allCases == [.money, .usage])

        let caps = ["proxy", "key_check", "oauth"]
        precondition(KeySetupMethod.available(provider: .openRouter, capabilities: caps) == [.paste, .computer, .signIn])
        precondition(KeySetupMethod.available(provider: .openAI, capabilities: caps) == [.paste, .computer])
        for id in ["gemini", "xai", "elevenlabs"] {
            precondition(KeySetupMethod.available(provider: Provider(rawValue: id), capabilities: caps) == [.paste, .computer])
        }
        precondition(KeySetupMethod.available(provider: Provider(rawValue: "elevenlabs"), capabilities: ["key_check", "usage_connection"]) == [.paste])
        precondition(KeySetupMethod.available(provider: .openRouter, capabilities: []) == [])
        precondition(SuccessNotice(message: "Saved").id != SuccessNotice(message: "Saved").id)
        var grant = try JSONDecoder().decode(GrantRecord.self, from: #"{"id":"g","app":{"id":"a","name":"Demo"},"vendor":"openai","key_id":"k","policy":{"mode":"ask"},"request_count":0}"#.data(using: .utf8)!)
        var key = KeyRecord(id: "k", provider: .openAI, label: "Demo", lastFour: "fake")
        precondition(!grant.needsKey(in: [key]))
        precondition(grant.needsKey(in: []))
        key.status = "removed"
        precondition(grant.needsKey(in: [key]))
        grant.keyID = nil
        precondition(grant.needsKey(in: [key]))
        grant.coupon = Coupon(id: "c", batchID: "b", app: .init(id: "a", name: "Demo", homepage: nil, iconURL: nil), vendor: .openAI, models: [], remainingUSD: 1, expiresAt: "", status: .active)
        precondition(!grant.needsKey(in: []))
        for tab in 0...3 {
            precondition(MainTabSwipe.destination(from: tab, horizontal: -120, vertical: 10) == (tab < 3 ? tab + 1 : nil))
            precondition(MainTabSwipe.destination(from: tab, horizontal: 120, vertical: 10) == (tab > 0 ? tab - 1 : nil))
        }
        precondition(MainTabSwipe.destination(from: 1, horizontal: -80, vertical: 0) == nil)
        precondition(MainTabSwipe.destination(from: 1, horizontal: -100, vertical: 100) == nil)
        precondition(MainTabSwipe.destination(from: -1, horizontal: -120, vertical: 0) == nil)
        let removalKey = KeyRecord(id: "remove-key", provider: .openAI, label: "Fixture", lastFour: "fake")
        let removal = ProviderRemoval(provider: .openAI, keys: [removalKey], generation: 0)
        precondition(removal.confirms("OpenAI") && removal.confirms(" openai "))
        precondition(!removal.confirms("") && !removal.confirms("Open") && !removal.confirms("Anthropic"))
        precondition(!removal.containsUnexpectedKeys([removalKey]))
        precondition(!removal.containsUnexpectedKeys([]))
        let newKey = KeyRecord(id: "new-key", provider: .openAI, label: "Added later", lastFour: "fake")
        precondition(removal.containsUnexpectedKeys([removalKey, newKey]))
        let otherKey = KeyRecord(id: "other-key", provider: .anthropic, label: "Other", lastFour: "fake")
        precondition(!removal.containsUnexpectedKeys([removalKey, otherKey]))
        print("R6 presentation checks passed")
    }
}
