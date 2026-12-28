@testable import HerdallMacCore
import XCTest

/// One test per trap in the daemon's access rules: each of them would silently give more access.
final class PhoneAccessTests: XCTestCase {
    private let mine = "phone-a"
    private let other = "phone-b"

    private func gate(_ enabled: Bool, mac: Bool = false, lan: Bool = false, relay: Bool = false, _ ids: [String] = []) -> GateConfig {
        GateConfig(enabled: enabled, allowLocalMac: mac, allowRemoteLan: lan, allowRemoteRelay: relay, approvedDeviceIds: ids)
    }

    private func notes(_ enabled: Bool, mac: Bool = false, lan: Bool = false, relay: Bool = false, _ ids: [String] = []) -> SteeringConfig {
        SteeringConfig(enabled: enabled, allowLocalMac: mac, allowRemoteLan: lan, allowRemoteRelay: relay, approvedDeviceIds: ids)
    }

    private func full(_ ids: [String]) -> AccessState {
        AccessState(
            gate: gate(true, mac: true, lan: true, relay: true, ids),
            steering: notes(true, mac: true, lan: true, relay: true, ids),
            handoff: HandoffConfig(allowRemoteIdleReply: true, allowedRepoRoots: ["/code"], approvedDeviceIds: ids)
        )
    }

    private func after(_ plan: PhoneLevelPlan, _ state: AccessState) -> AccessState {
        state.applying(plan.removals + plan.additions)
    }

    // MARK: Effective level

    func testLevelIsEffectiveAndNotListMembership() {
        XCTAssertEqual(AccessState().level(of: mine), .watch)
        XCTAssertEqual(full([mine]).level(of: mine), .watchAnswerAndMessage)
        XCTAssertEqual(full([mine]).level(of: other), .watch)

        // Listed, but the switch or every transport is off: the phone can only watch.
        XCTAssertEqual(AccessState(gate: gate(false, lan: true, [mine])).level(of: mine), .watch)
        XCTAssertEqual(AccessState(gate: gate(true, mac: true, [mine])).level(of: mine), .watch)
        XCTAssertEqual(AccessState(gate: gate(true, relay: true, [mine])).level(of: mine), .watchAndAnswer)
    }

    func testAnyOtherMixIsCustomAndIsDescribed() {
        let onlyNotes = AccessState(steering: notes(true, lan: true, [mine]))
        XCTAssertEqual(onlyNotes.level(of: mine), .custom)
        XCTAssertEqual(onlyNotes.rightsLine(of: mine), "It can send notes and pause.")

        var noReply = full([mine])
        noReply.handoff = HandoffConfig(approvedDeviceIds: [mine])
        XCTAssertEqual(noReply.level(of: mine), .custom)
        XCTAssertEqual(noReply.rightsLine(of: mine), "It can answer and send notes and pause.")

        let answersAndHandoff = AccessState(
            gate: gate(true, lan: true, [mine]),
            handoff: HandoffConfig(allowRemotePlanHandoff: true, approvedDeviceIds: [mine])
        )
        XCTAssertEqual(answersAndHandoff.level(of: mine), .custom)
        XCTAssertTrue(answersAndHandoff.plan(for: mine, level: .custom).additions.isEmpty)
        XCTAssertTrue(answersAndHandoff.plan(for: mine, level: .custom).removals.isEmpty)
    }

    func testEveryLevelIsReachedFromEveryLevel() {
        let starts = [AccessState(), full([mine]), full([other]), AccessState(gate: gate(false, [mine, other]))]
        for start in starts {
            for level in PhoneLevel.choices {
                XCTAssertEqual(after(start.plan(for: mine, level: level), start).level(of: mine), level)
            }
        }
    }

    // MARK: Trap 1: a switch wakes every phone in the list

    func testSwitchingTheGateOnKeepsSleepingPhonesOut() {
        let start = AccessState(gate: gate(false, lan: true, [other]))
        let plan = start.plan(for: mine, level: .watchAndAnswer)
        XCTAssertEqual(plan.wouldAlsoGain, [other])
        XCTAssertEqual(plan.removals, [.gate(GatePatch(removeDeviceId: other))])
        XCTAssertEqual(after(plan, start).level(of: other), .watch)

        // Only when the user saw the list and said yes.
        let agreed = start.plan(for: mine, level: .watchAndAnswer, others: .letThemGain)
        XCTAssertEqual(agreed.wouldAlsoGain, [other])
        XCTAssertTrue(agreed.removals.isEmpty)
        XCTAssertEqual(after(agreed, start).level(of: other), .watchAndAnswer)
    }

    func testNotesAndRepliesWakeSleepingPhonesToo() {
        let start = AccessState(
            gate: gate(true, lan: true, [mine, other]),
            steering: notes(false, [other]),
            handoff: HandoffConfig(approvedDeviceIds: [other])
        )
        let plan = start.plan(for: mine, level: .watchAnswerAndMessage)
        XCTAssertEqual(plan.wouldAlsoGain, [other])
        XCTAssertEqual(after(plan, start).level(of: mine), .watchAnswerAndMessage)
        // The other phone keeps what it had: answering.
        XCTAssertEqual(after(plan, start).rights(of: other), start.rights(of: other))
        XCTAssertTrue(plan.wouldLose.isEmpty)
    }

    func testAWorkingListIsNotWidened() {
        // Answers work on this network only. Adding a phone must not also open the relay for the other one.
        let start = AccessState(gate: gate(true, lan: true, [other]))
        let plan = start.plan(for: mine, level: .watchAndAnswer)
        XCTAssertEqual(plan.additions, [.gate(GatePatch(addDeviceId: mine))])
        XCTAssertTrue(plan.wouldAlsoGain.isEmpty)
        XCTAssertEqual(after(plan, start).rights(of: other), [.answerNearby])
    }

    // MARK: Trap 2: the Mac's own switch

    func testEveryEnablingCallNamesTheMacSwitch() {
        // Without the explicit false, the daemon would switch answering on the Mac on as well.
        let plan = AccessState().plan(for: mine, level: .watchAnswerAndMessage)
        for case .gate(let patch) in plan.additions where patch.enabled == true {
            XCTAssertEqual(patch.allowLocalMac, false)
        }
        for case .steering(let patch) in plan.additions where patch.enabled == true {
            XCTAssertEqual(patch.allowLocalMac, false)
        }
        let result = after(plan, AccessState())
        XCTAssertFalse(result.gate.allowLocalMac)
        XCTAssertFalse(result.steering.allowLocalMac)

        // A flag left over from a gate that is off has no effect today and must not get one.
        let leftOver = AccessState(gate: gate(false, mac: true))
        XCTAssertFalse(after(leftOver.plan(for: mine, level: .watchAndAnswer), leftOver).gate.allowLocalMac)
        // A Mac that answers today keeps doing so.
        let macOn = AccessState(gate: gate(true, mac: true))
        XCTAssertTrue(after(macOn.plan(for: mine, level: .watchAndAnswer), macOn).gate.allowLocalMac)
    }

    func testThePatchMirrorsWhatTheDaemonDoes() {
        XCTAssertTrue(GatePatch(enabled: true).applied(to: GateConfig()).allowLocalMac)
        XCTAssertTrue(GatePatch(enabled: true, allowRemoteLan: true).applied(to: GateConfig()).allowLocalMac)
        XCTAssertFalse(GatePatch(enabled: true).applied(to: gate(false, lan: true)).allowLocalMac)
        XCTAssertEqual(GatePatch(addAgent: .cline).applied(to: GateConfig()).enabledAgents, [.claude])
        XCTAssertTrue(SteeringPatch(enabled: true).applied(to: SteeringConfig()).allowLocalMac)
    }

    // MARK: Trap 3: replies and handoffs share one list

    func testARaisedPhoneDoesNotSwitchHandoffsOnAndASharedListIsReported() {
        let plan = AccessState().plan(for: mine, level: .watchAnswerAndMessage)
        XCTAssertFalse(after(plan, AccessState()).handoff.allowRemotePlanHandoff)

        // The other phone may start handoffs today. Replies would come on top, and keeping it out
        // takes the handoffs away: both are said before anything changes.
        let start = AccessState(handoff: HandoffConfig(allowRemotePlanHandoff: true, approvedDeviceIds: [other]))
        let shared = start.plan(for: mine, level: .watchAnswerAndMessage)
        XCTAssertEqual(shared.wouldAlsoGain, [other])
        XCTAssertEqual(shared.wouldLose, [other])
    }

    // MARK: Replies to open sessions: a switch of their own

    private func openReplies(mac: Bool, phones: Bool, _ ids: [String]) -> AccessState {
        AccessState(handoff: HandoffConfig(openReplyEnabled: mac, allowRemoteOpenReply: phones, approvedDeviceIds: ids))
    }

    func testOpenRepliesNeedBothSwitchesAndTheList() {
        XCTAssertEqual(openReplies(mac: true, phones: true, [mine]).rights(of: mine), [.openReply])
        XCTAssertEqual(openReplies(mac: true, phones: true, [mine]).rights(of: other), [])
        XCTAssertEqual(openReplies(mac: true, phones: false, [mine]).rights(of: mine), [])
        XCTAssertEqual(openReplies(mac: false, phones: true, [mine]).rights(of: mine), [])
        XCTAssertEqual(openReplies(mac: true, phones: true, [mine]).rightsLine(of: mine), "It can reply to open sessions.")
    }

    func testNoLevelSwitchesOpenRepliesOn() {
        for level in PhoneLevel.choices {
            let next = after(AccessState().plan(for: mine, level: level), AccessState())
            XCTAssertFalse(next.handoff.openReplyEnabled)
            XCTAssertFalse(next.handoff.allowRemoteOpenReply)
        }
        // On for the Mac only: raising a phone does not open it for phones.
        let macOnly = openReplies(mac: true, phones: false, [])
        XCTAssertFalse(after(macOnly.plan(for: mine, level: .watchAnswerAndMessage), macOnly).rights(of: mine).contains(.openReply))
    }

    func testTheHighestLevelSaysWhenItBringsOpenReplies() {
        let on = openReplies(mac: true, phones: true, [])
        XCTAssertTrue(after(on.plan(for: mine, level: .watchAnswerAndMessage), on).rights(of: mine).contains(.openReply))
        XCTAssertEqual(
            on.explanation(of: .watchAnswerAndMessage, for: mine),
            "Also send notes, pause an agent, continue finished work and reply to open sessions."
        )
        XCTAssertEqual(on.explanation(of: .watchAndAnswer, for: mine), PhoneLevel.watchAndAnswer.explanation)
        for off in [openReplies(mac: true, phones: false, []), openReplies(mac: false, phones: true, [])] {
            XCTAssertEqual(off.explanation(of: .watchAnswerAndMessage, for: mine), PhoneLevel.watchAnswerAndMessage.explanation)
        }
    }

    func testOpenRepliesKeepTheHighestLevelButNoLowerOne() {
        var state = full([mine])
        state.handoff = HandoffPatch(openReplyEnabled: true, allowRemoteOpenReply: true).applied(to: state.handoff)
        XCTAssertTrue(state.rights(of: mine).contains(.openReply))
        XCTAssertEqual(state.level(of: mine), .watchAnswerAndMessage)

        // "Watch and answer" would hide that this phone can type into a session.
        var answers = openReplies(mac: true, phones: true, [mine])
        answers.gate = gate(true, lan: true, [mine])
        XCTAssertEqual(answers.level(of: mine), .custom)
        XCTAssertEqual(answers.rightsLine(of: mine), "It can answer and reply to open sessions.")
        XCTAssertEqual(after(answers.plan(for: mine, level: .watchAndAnswer), answers).rights(of: mine), [.answerNearby])
    }

    /// `herdall replies` can give and take this right for one phone alone.
    func testAPhoneCanHaveOpenRepliesAloneOrLackOnlyThem() throws {
        let json = #"""
        {"open_reply_enabled":true,"allow_remote_open_reply":true,"allow_remote_idle_reply":true,
         "approved_device_ids":["\#(other)"],"open_reply_device_ids":["\#(mine)"]}
        """#
        let state = AccessState(handoff: try JSONDecoder().decode(HandoffConfig.self, from: Data(json.utf8)))
        XCTAssertEqual(state.rights(of: mine), [.openReply])
        XCTAssertEqual(state.rights(of: other), [.reply])
        XCTAssertEqual(after(state.plan(for: mine, level: .watch), state).rights(of: mine), [])
        XCTAssertTrue(after(state.plan(for: "third", level: .watchAnswerAndMessage), state).rights(of: "third").contains(.openReply))

        // A phone at the highest level that lost only this right: the text does not promise it, and
        // the level gives it back.
        var full = after(state.plan(for: "third", level: .watchAnswerAndMessage), state)
        full.handoff = HandoffConfig(
            allowRemoteIdleReply: true, openReplyEnabled: true, allowRemoteOpenReply: true,
            approvedDeviceIds: ["third"], openReplyDeviceIds: []
        )
        XCTAssertEqual(full.level(of: "third"), .watchAnswerAndMessage)
        XCTAssertEqual(
            full.explanation(of: .watchAnswerAndMessage, for: "third"), PhoneLevel.watchAnswerAndMessage.explanation
        )
        XCTAssertTrue(full.explanation(of: .watchAnswerAndMessage, for: mine).contains("open sessions"))
        XCTAssertTrue(after(full.plan(for: "third", level: .watchAnswerAndMessage), full).rights(of: "third").contains(.openReply))

        // The switch in the Mac app is for every phone that may send messages.
        let again = [AccessChange.handoff(HandoffPatch(allowRemoteOpenReply: true))]
        XCTAssertEqual(state.phonesGaining(from: again), [other])
        XCTAssertEqual(state.applying(again).rights(of: mine), [])
    }

    func testEitherSwitchAsksWhenItGivesPhonesMore() {
        let phones = [AccessChange.handoff(HandoffPatch(allowRemoteOpenReply: true))]
        let mac = [AccessChange.handoff(HandoffPatch(openReplyEnabled: true))]
        XCTAssertEqual(openReplies(mac: true, phones: false, [mine, other]).phonesGaining(from: phones), [mine, other])
        XCTAssertEqual(openReplies(mac: true, phones: false, []).phonesGaining(from: phones), [])
        // The switch for phones was left on: the Mac's own switch would wake them.
        XCTAssertEqual(openReplies(mac: false, phones: true, [other]).phonesGaining(from: mac), [other])
        XCTAssertEqual(openReplies(mac: false, phones: false, [other]).phonesGaining(from: mac), [])
    }

    func testTheButtonOnTheMacWakesNoPhone() {
        let off = openReplies(mac: false, phones: true, [other])
        let next = AnswerSetup.turnOnOpenReplies(handoff: off.handoff).applied(to: off.handoff)
        XCTAssertTrue(next.openReplyEnabled)
        XCTAssertTrue(AccessState(handoff: next).rights(of: other).isEmpty)
        // What phones may do already stays.
        let on = openReplies(mac: true, phones: true, [other]).handoff
        XCTAssertEqual(AnswerSetup.turnOnOpenReplies(handoff: on).applied(to: on), on)
    }

    // MARK: Trap 4: folders

    func testNoPlanEverAddsAFolder() {
        for level in PhoneLevel.choices {
            for case .handoff(let patch) in AccessState().plan(for: mine, level: level).additions {
                XCTAssertNil(patch.addRepoRoot)
            }
        }
    }

    // MARK: Trap 5: lowering

    func testLoweringOnlyTakesThisPhoneOut() {
        let start = full([mine, other])
        let plan = start.plan(for: mine, level: .watch)
        XCTAssertTrue(plan.additions.isEmpty)
        XCTAssertEqual(plan.removals, [
            .handoff(HandoffPatch(removeDeviceId: mine)),
            .steering(SteeringPatch(removeDeviceId: mine)),
            .gate(GatePatch(removeDeviceId: mine)),
        ])
        let result = after(plan, start)
        XCTAssertEqual(result.level(of: other), .watchAnswerAndMessage)
        XCTAssertTrue(result.gate.enabled)
    }

    func testLoweringAlsoClearsListsThatSleepToday() {
        // "Watch and answer" today, but still in the notes list: a later switch would raise it.
        let start = AccessState(gate: gate(true, lan: true, [mine]), steering: notes(false, [mine]))
        let plan = start.plan(for: mine, level: .watchAndAnswer)
        XCTAssertEqual(after(plan, start).steering.approvedDeviceIds, [])
    }

    // MARK: Trap 6: three calls, not one

    private final class FakeAdmin: AccessAdmin {
        var state: AccessState
        var failing: (AccessChange) -> Bool
        var sent: [AccessChange] = []
        var canRead = true

        init(_ state: AccessState, failing: @escaping (AccessChange) -> Bool = { _ in false }) {
            self.state = state
            self.failing = failing
        }

        func readAccess() async throws -> AccessState {
            guard canRead else { throw LocalClientError.invalidResponse }
            return state
        }

        func send(_ change: AccessChange) async throws {
            sent.append(change)
            if failing(change) { throw LocalClientError.httpError(500, "disk full") }
            state = state.applying([change])
        }
    }

    func testAnsweringPhonesAreOnlyThoseThatCanAnswerNow() {
        XCTAssertEqual(AccessState().answeringDeviceIds, [])
        XCTAssertEqual(full([mine]).answeringDeviceIds, [mine])
        // Listed, but answering is switched off, or the phone may only send notes.
        XCTAssertEqual(AccessState(gate: gate(false, lan: true, [mine])).answeringDeviceIds, [])
        XCTAssertEqual(AccessState(steering: notes(true, lan: true, [mine])).answeringDeviceIds, [])
    }

    func testRaisingStopsAtTheFirstFailureAndReadsBack() async {
        let admin = FakeAdmin(AccessState()) { if case .steering = $0 { return true } else { return false } }
        let result = await carryOut(AccessState().plan(for: mine, level: .watchAnswerAndMessage), with: admin)
        XCTAssertEqual(admin.sent.count, 2)
        XCTAssertEqual(result.state?.level(of: mine), .watchAndAnswer)
        XCTAssertEqual(result.problem, "Not everything was changed. Something went wrong in Herdall's background service. Try again.")
    }

    func testLoweringFinishesEveryRemovalAfterAFailure() async {
        let start = full([mine])
        let admin = FakeAdmin(start) { if case .handoff = $0 { return true } else { return false } }
        let result = await carryOut(start.plan(for: mine, level: .watch), with: admin)
        XCTAssertEqual(admin.sent.count, 3)
        XCTAssertEqual(result.state?.rights(of: mine), [.reply])
        XCTAssertNotNil(result.problem)
    }

    func testNothingIsSwitchedOnWhenAnotherPhoneCouldNotBeTakenOut() async {
        let start = AccessState(gate: gate(false, [other]))
        let admin = FakeAdmin(start) { $0 == .gate(GatePatch(removeDeviceId: self.other)) }
        let result = await carryOut(start.plan(for: mine, level: .watchAndAnswer), with: admin)
        XCTAssertEqual(admin.sent.count, 1)
        XCTAssertFalse(admin.state.gate.enabled)
        XCTAssertNotNil(result.problem)
    }

    func testAnUnreadableResultIsNeverReportedAsSuccess() async {
        let admin = FakeAdmin(AccessState())
        admin.canRead = false
        let result = await carryOut(AccessState().plan(for: mine, level: .watchAndAnswer), with: admin)
        XCTAssertNil(result.state)
        XCTAssertNotNil(result.problem)
    }

    // MARK: Turning answering on for the Mac

    func testTurningOnTheMacWakesNeitherPhonesNorOtherAgents() {
        let off = GateConfig(
            enabled: false, allowRemoteLan: true, allowRemoteRelay: true,
            approvedDeviceIds: [other], enabledAgents: [.claude, .gemini]
        )
        let next = AnswerSetup.turnOn(.codex, gate: off).applied(to: off)
        XCTAssertEqual(next.enabledAgents, [.codex])
        XCTAssertTrue(AnswerSetup.isOn(.codex, gate: next))
        XCTAssertFalse(AnswerSetup.isOn(.claude, gate: next))
        XCTAssertTrue(AccessState(gate: next).rights(of: other).isEmpty)
    }

    func testTurningOnTheMacLeavesAWorkingGateAlone() {
        let on = GateConfig(enabled: true, allowRemoteLan: true, approvedDeviceIds: [other], enabledAgents: [.claude, .gemini])
        let next = AnswerSetup.turnOn(.codex, gate: on).applied(to: on)
        XCTAssertEqual(next.enabledAgents, [.claude, .gemini, .codex])
        XCTAssertEqual(AccessState(gate: next).rights(of: other), [.answerNearby])
        XCTAssertTrue(AnswerSetup.isOn(.codex, gate: next))
    }

    func testNotesFromTheMacWakeNoPhone() {
        let off = notes(false, lan: true, relay: true, [other])
        let next = AnswerSetup.turnOnNotes(steering: off).applied(to: off)
        XCTAssertTrue(next.enabled && next.allowLocalMac)
        XCTAssertTrue(AccessState(steering: next).rights(of: other).isEmpty)

        let on = notes(true, lan: true, [other])
        XCTAssertEqual(
            AccessState(steering: AnswerSetup.turnOnNotes(steering: on).applied(to: on)).rights(of: other),
            [.notesNearby]
        )
    }

    func testTheOfferIsHonestPerAgent() {
        for agent in [AgentKind.antigravity, .cline, .windsurf, .custom] {
            XCTAssertNil(AnswerOffer(agent: agent, agentName: agent.plainName))
        }
        XCTAssertEqual(
            AnswerOffer(agent: .claude, agentName: "Claude")?.text,
            "You can answer Claude from here. Its own prompt stays open too, so use whichever is closer."
        )
        let codex = AnswerOffer(agent: .codex, agentName: "Codex")
        XCTAssertFalse(codex?.text.contains("stays open") ?? true)
        XCTAssertNotNil(codex?.nextStep)
        XCTAssertFalse(AnswerOffer(agent: .grok, agentName: "Cursor")?.text.contains("stays open") ?? true)
    }

    func testRuleLabels() {
        XCTAssertEqual(allowRuleLabel("Edit src/routes/*"), "Allow edits in src/routes for 30 min")
        XCTAssertEqual(allowRuleLabel("Edit README.md"), "Allow edits to README.md for 30 min")
        XCTAssertEqual(allowRuleLabel("npm test*"), "Allow commands that start with npm test for 30 min")
    }
}
