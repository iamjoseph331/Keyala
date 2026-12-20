// swiftc -D DEBUG ios/Keyala/ExtendedAccess.swift ios/Tests/ExtendedAccessChecks.swift -o /tmp/ea-check && /tmp/ea-check
import Foundation

@main enum ExtendedAccessChecks {
    typealias EA = ExtendedAccess

    @MainActor static func main() async {
        let start = Date(timeIntervalSince1970: 123456)
        let clock = EA.ServerClock(serverTime: start)
        let off = EA.Scope(account: "a", revision: "1")
        precondition(!off.enabled && off.wait == .ten)
        precondition(EA.Wait.allCases.map(\.rawValue) == [600, 1800, 3600, 86400])
        precondition(EA.Connection.allCases.map(\.rawValue) == [86400, 604800, 1209600, 2592000])
        precondition(EA.Wait(rawValue: 601) == nil && EA.Connection(rawValue: 0) == nil)
        precondition(!EA.Snapshot(scope: off, clock: clock).available)
        precondition(!EA.Snapshot(scope: off, clock: clock, capability: false).available)
        let initial = EA.Snapshot(scope: off, clock: clock, capability: true)
        precondition(!off.allows(.wait(.day)) && !off.allows(.pair(.month)))
        let on = EA.Scope(account: "a", revision: "2", enabled: true, wait: .hour)
        let active = EA.Snapshot(scope: on, clock: clock, capability: true)
        var calls = 0
        var saves = 0
        func run(_ change: EA.Change, _ reviewed: EA.Snapshot, _ latest: EA.Snapshot?,
                 error: EA.Outcome? = nil, save: Bool = true) async -> EA.Outcome {
            await EA.confirm(change, reviewed: reviewed, verify: {
                calls += 1
                if let error { throw error }
            }, refresh: { latest }, submit: { scope, action in
                precondition(scope == reviewed.scope && action == change)
                saves += 1
                return save
            })
        }
        for failure in [EA.Outcome.cancelled, .unavailable, .failed] {
            let result = await run(.enable, initial, initial, error: failure)
            precondition(result == failure)
        }
        let other = EA.Snapshot(scope: .init(account: "b", revision: "1"), clock: clock, capability: true)
        let revised = EA.Snapshot(scope: .init(account: "a", revision: "2"), clock: clock, capability: true)
        for fresh in [nil, other, revised, EA.Snapshot(scope: off, clock: clock)] {
            let result = await run(.enable, initial, fresh)
            precondition(result == .stale)
        }
        precondition(calls == 7 && saves == 0)
        let failed = await run(.enable, initial, initial, save: false)
        precondition(failed == .saveFailed && !initial.scope.enabled)
        for change in [EA.Change.disable, .wait(.thirty), .wait(.day)] {
            let result = await run(change, active, active)
            precondition(result == .submitted)
        }
        precondition(calls == 9)
        var pairing = on
        pairing.pairingID = "p"
        pairing.codeExpiry = start.addingTimeInterval(600)
        let pair = EA.Snapshot(scope: pairing, clock: clock, capability: true)
        let expired = EA.Snapshot(scope: pairing, clock: .init(serverTime: pairing.codeExpiry!), capability: true)
        let stale = await run(.pair(.week), pair, expired)
        precondition(stale == .stale && calls == 10 && saves == 4)
        let accepted = await run(.pair(.month), pair, pair)
        precondition(accepted == .submitted && calls == 11 && saves == 5)
        let deadline = start.addingTimeInterval(1800)
        let pending = EA.Pending(id: "r", revision: "1", created: start, expiry: deadline)
        func time(_ seconds: Int) -> Date { clock.time(at: clock.sampled.advanced(by: .seconds(seconds))) }
        precondition(!pending.requiresReview(at: time(599)) && pending.requiresReview(at: time(600)))
        precondition(pending.remaining(at: time(1799)) == 1 && pending.remaining(at: time(1801)) == 0)
        precondition(!pending.stillCurrent(pending, at: deadline) && !pending.stillCurrent(nil, at: start))
        precondition(!pending.stillCurrent(.init(id: "r", revision: "2", created: start, expiry: deadline), at: start))
        let warnings = ["en", "zh-Hant", "ja"].map { AccessCopy(locale: Locale(identifier: $0)).warning }
        precondition(Set(warnings).count == 3 && warnings.allSatisfy { $0.contains("24") })
        print("Extended Access checks passed")
    }
}
