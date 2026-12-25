@testable import HerdallMacCore
import XCTest

final class HandoffStartTests: XCTestCase {
    private var folder: URL!

    override func setUpWithError() throws {
        // Every character that could end a quote or run something.
        folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("it's a \"$(touch x)\" `test`; '\u{301}; touch x; exit; '\u{FE0F}\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try FileManager.default.removeItem(at: folder)
    }

    /// Runs the script with a stand-in agent that prints its folder and arguments.
    private func run(_ agent: AgentKind, brief: String?, in workFolder: URL? = nil) throws -> (output: String, status: Int32, left: [String]) {
        let program = folder.appendingPathComponent("agent")
        let briefFile = folder.appendingPathComponent("brief.md")
        let script = folder.appendingPathComponent("start.command")
        try "#!/bin/sh\npwd -P\nfor a in \"$@\"; do printf '<%s>\\n' \"$a\"; done\n".write(to: program, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: program.path)
        try brief?.write(to: briefFile, atomically: true, encoding: .utf8)
        try XCTUnwrap(HandoffStart.script(
            agent: agent, programPath: program.path, folder: (workFolder ?? folder).path, briefPath: briefFile.path
        )).write(to: script, atomically: true, encoding: .utf8)

        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/sh")
        process.arguments = [script.path]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        try process.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let left = try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted()
        return (String(decoding: data, as: UTF8.self), process.terminationStatus, left)
    }

    func testTheAgentGetsTheWholeBriefInPlanModeAndNothingStaysOnDisk() throws {
        let brief = "# Task Handoff — app\n\nIt's \"quoted\", $HOME `date` $(touch y) \\n %s !! çğış 🙂\n\n" + String(repeating: "line\n", count: 5000) + "end"
        let path = folder.resolvingSymlinksInPath().path
        for (agent, arguments) in [
            (AgentKind.claude, "<--permission-mode>\n<plan>\n"),
            (.antigravity, "<--mode>\n<plan>\n<-i>\n"),
        ] {
            let result = try run(agent, brief: brief)
            XCTAssertTrue(result.output.hasSuffix("\(path)\n\(arguments)<\(brief)>\n"), String(result.output.prefix(400)))
            XCTAssertEqual(result.left, ["agent"])
        }
    }

    func testNothingStartsWithoutTheBriefOrTheFolder() throws {
        let noBrief = try run(.claude, brief: nil)
        XCTAssertEqual(noBrief.status, 1)
        XCTAssertEqual(noBrief.output, "The brief is gone. Start again from Herdall.\n")
        let noFolder = try run(.claude, brief: "# Brief", in: folder.appendingPathComponent("gone"))
        XCTAssertEqual(noFolder.status, 1)
        XCTAssertEqual(noFolder.output, "The folder of this session could not be opened.\n")
        XCTAssertEqual(noFolder.left, ["agent"])
    }

    func testAQuoteWithACombiningMarkStaysQuoted() {
        XCTAssertEqual(Array(HandoffStart.quoted("a'\u{301}b").unicodeScalars), Array("'a'\\''\u{301}b'".unicodeScalars))
    }

    func testOnlyAgentsWithAnInteractivePlanModeCanStart() {
        XCTAssertEqual(AgentKind.allCases.filter { HandoffStart.program(for: $0) != nil }.map(\.rawValue).sorted(), ["antigravity", "claude"])
        XCTAssertNil(HandoffStart.script(agent: .codex, programPath: "/x", folder: "/", briefPath: "/b"))
    }

    func testAnotherAppForScriptsNeverGetsTheBrief() {
        XCTAssertEqual(HandoffStart.terminalBundleId(defaultHandler: "com.googlecode.iterm2"), "com.googlecode.iterm2")
        XCTAssertEqual(HandoffStart.terminalBundleId(defaultHandler: "com.apple.dt.Xcode"), "com.apple.Terminal")
        XCTAssertEqual(HandoffStart.terminalBundleId(defaultHandler: nil), "com.apple.Terminal")
    }
}
