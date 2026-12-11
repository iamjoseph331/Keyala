import Foundation
import CryptoKit

/// Run against an isolated KEYALA_VENDOR_MOCK=1 loopback backend with Typst installed.
@main struct KeyManagementIntegrationChecks {
    static func main() async throws {
        let base = CommandLine.arguments.dropFirst().first ?? "http://127.0.0.1:8128"
        let widgetOnly = CommandLine.arguments.dropFirst(2).contains("--widget-only")
        guard let url = URL(string: base), url.scheme == "http", url.host == "127.0.0.1" else { fatalError("Loopback mock only") }
        let api = APIClient(baseURL: base, allowLocalHTTP: true, token: nil)
        let email = "key28-" + UUID().uuidString + "@example.com"
        let login = try await api.devLogin(email: email); api.token = login.sessionToken
        do {
            try await check(api, base: base, widgetOnly: widgetOnly)
        } catch {
            _ = try? await api.deleteAccount(AccountDeletionRequest(email: email))
            throw error
        }
        _ = try await api.deleteAccount(AccountDeletionRequest(email: email))
        if widgetOnly {
            print("KEYALA-31 native API checks passed: exact pending count and nullable 14/30-day usage")
        } else {
            print("KEYALA-28 native integration passed: multi-Key CRUD, explicit binding, dispatch attribution, rotation, UTC usage, statement filtering/freeze/hash/CSV/PDF and cleanup")
        }
    }

    private static func check(_ api: APIClient, base: String, widgetOnly: Bool) async throws {
        let providers = try await api.providers(); precondition(providers.contains { $0.id == "openai" })
        let first = try await api.addKey(provider: .openAI, value: "sk-local-key28-test-first", label: "=Work", purpose: "Work", project: "R+D專案")
        let second = try await api.addKey(provider: .openAI, value: "sk-local-key28-test-second", label: "Private", purpose: "Private", project: "Project B")
        precondition(first.id != second.id)
        let keys = try await api.keys(); precondition(keys.count == 2 && Set(keys.map(\.id)).count == 2)
        var requestIDs: [String] = []
        var appIDs: [String] = []
        var grantIDs: [String] = []
        for (key, name) in [(first, "Work statement app"), (second, "PRIVATE-DO-NOT-EXPORT")] {
            let app = try await wire(base, "/v1/apps", body: ["name": name])
            let secret = app["app_secret"] as! String; appIDs.append(app["app_id"] as! String)
            let connection = try await wire(base, "/v1/connect", token: secret, body: ["vendor": "openai"])
            let code = connection["connect_code"] as! String
            let preview = try await api.connectPreview(code: code)
            precondition(preview.keys?.count == 2)
            try await api.connectDecision(code: code, approve: true, policy: .once, billingVendor: preview.keyProvider, keyID: key.id)
            let connected = try await wire(base, "/v1/connect/" + code, token: secret)
            let token = connected["grant_token"] as! String
            let pending = try await wire(base, "/v1/openai/chat/completions", token: token, body: ["model": "gpt-4o-mini", "max_tokens": 16, "messages": [["role": "user", "content": "Fictional local check"]]])
            let id = pending["request_id"] as! String; requestIDs.append(id)
            let waiting = try await api.inboxSummary()
            precondition(waiting.pendingCount == 1 && !waiting.asOf.isEmpty)
            _ = try await api.decide(id: id, approve: true)
            var result = try await api.request(id: id)
            for _ in 0..<80 where result.status == "pending" || result.status == "approved" || result.status == "sending" {
                try await Task.sleep(for: .milliseconds(100)); result = try await api.request(id: id)
            }
            precondition(result.status == "completed" && result.keyID == key.id && result.keyVersion == 1)
            precondition(result.actualCostMicrousd != nil && result.inputTokens != nil)
        }
        let emptyInbox = try await api.inboxSummary()
        precondition(emptyInbox.pendingCount == 0)
        let trend = UsagePeriod.days(14)
        let widgetDays = try await api.usage(from: trend.from, to: trend.to, groupBy: nil)
        precondition(widgetDays.source == "keyala" && widgetDays.series.count == 14 && widgetDays.groups.isEmpty)
        precondition(widgetDays.series.filter { $0.stats.costMicro == nil }.count == 13)
        if widgetOnly {
            let month = UsagePeriod.days(30)
            let widgetSpending = try await api.usage(from: month.from, to: month.to, groupBy: "vendor")
            precondition(widgetSpending.source == "keyala" && widgetSpending.series.count == 30)
            precondition(widgetSpending.groups.count == 1 && widgetSpending.groups[0].id == "openai")
            precondition(widgetSpending.totals.costMicro == widgetSpending.groups[0].totals.costMicro)
            return
        }
        let grants = try await api.grants(); grantIDs = grants.map(\.id)
        precondition(grants.count == 2 && Set(grants.compactMap(\.keyID)) == [first.id, second.id])
        let rebound = try await api.rebindGrant(id: grantIDs[0], keyID: first.id); precondition(rebound.keyID == first.id)
        let edited = try await api.updateKey(id: first.id, name: "=Work renamed", purpose: "Expense", project: "R+D專案")
        precondition(edited.purpose == "Expense")
        let rotated = try await api.replaceKey(id: first.id, secret: "sk-local-key28-test-rotated")
        precondition(rotated.id == first.id && rotated.keyVersion == 2)
        let checked = try await api.checkKey(id: first.id); precondition(checked.check?.checkedAt != nil)
        let period = UsagePeriod.days(7)
        let usage = try await api.usage(from: period.from, to: period.to, groupBy: "key")
        precondition(usage.totals.completed == 2 && usage.groups.count == 2 && usage.totals.costMicro != nil)
        var draft = StatementDraft(period: period, scope: StatementScope(), appIDs: [appIDs[0]], formats: ["pdf", "csv"], language: "ja", granularity: "key_app_model", userLabel: "Example department")
        var projectDraft = draft; projectDraft.scope = StatementScope(type: "project", id: "R+D專案")
        let projectOptions = try await api.statementOptions(projectDraft)
        precondition(projectOptions.apps.count == 1 && projectOptions.apps[0].id == appIDs[0], "Literal plus and Unicode project filters must survive URL encoding")
        let options = try await api.statementOptions(draft); precondition(Set(options.apps.map(\.id)) == Set(appIDs))
        let statement = try await api.issueStatement(draft)
        precondition(statement.appIDs == [appIDs[0]] && statement.apps.count == 1 && statement.number?.hasPrefix("KS-") == true)
        precondition(statement.totals.requests == 1 && statement.totals.feeMicro == 0)
        for file in statement.files {
            let bytes = try await api.statementFile(id: statement.id, format: file.format)
            precondition(bytes.count == file.bytes && SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined() == file.sha256)
            if file.format == "csv" {
                let text = String(data: bytes, encoding: .utf8)!
                precondition(bytes.starts(with: [0xEF, 0xBB, 0xBF]))
                precondition(!text.contains("PRIVATE-DO-NOT-EXPORT") && text.contains("'=Work renamed"))
                precondition(text.contains("statement_no") && text.contains("price_table"))
            } else { precondition(bytes.starts(with: Data("%PDF-".utf8))) }
        }
        let page = try await api.statements(); precondition(page.items.contains { $0.id == statement.id })
        _ = try await api.updateKey(id: first.id, name: "Changed after issue", purpose: "Expense", project: "R+D專案")
        let frozen = try await api.statement(id: statement.id); precondition(frozen.files.map(\.sha256) == statement.files.map(\.sha256))
        draft.language = "zh-Hant"; draft.formats = ["pdf"]
        let chinese = try await api.issueStatement(draft); precondition(chinese.files.count == 1 && chinese.files[0].format == "pdf")
        try await api.deleteStatement(id: chinese.id)
        try await api.deleteStatement(id: statement.id)
        try await api.deleteKey(id: second.id)
        let remaining = try await api.keys(); precondition(remaining.count == 1 && remaining[0].id == first.id)
    }
    static func wire(_ base: String, _ path: String, token: String? = nil, body: [String: Any]? = nil) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: base + path)!)
        if let body { request.httpMethod = "POST"; request.httpBody = try JSONSerialization.data(withJSONObject: body); request.setValue("application/json", forHTTPHeaderField: "Content-Type") }
        if let token { request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization") }
        request.setValue("0", forHTTPHeaderField: "X-Keyala-Wait")
        request.setValue(UUID().uuidString, forHTTPHeaderField: "Idempotency-Key")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else { throw APIError.http((response as? HTTPURLResponse)?.statusCode ?? 0, String(data: data, encoding: .utf8) ?? path) }
        return try JSONSerialization.jsonObject(with: data) as! [String: Any]
    }
}
