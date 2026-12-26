@testable import HerdallMacCore
import Network
import XCTest

/// What the client makes of the answer to a reply. A reply must never look unsent when it may have arrived.
final class ReplyDeliveryTests: XCTestCase {
    private var listener: NWListener?
    private var root: URL?

    override func tearDown() {
        listener?.cancel()
        if let root { try? FileManager.default.removeItem(at: root) }
    }

    /// A daemon that gives every request the same raw answer; nil hangs up after reading it.
    private func client(answering answer: String?) async throws -> LocalHerdallClient {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        listener.newConnectionHandler = { connection in
            connection.start(queue: .global())
            connection.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { _, _, _, _ in
                guard let answer else { return connection.cancel() }
                connection.send(content: Data(answer.utf8), completion: .contentProcessed { _ in connection.cancel() })
            }
        }
        let ready = expectation(description: "listening")
        listener.stateUpdateHandler = { if case .ready = $0 { ready.fulfill() } }
        listener.start(queue: .global())
        await fulfillment(of: [ready], timeout: 5)

        let root = FileManager.default.temporaryDirectory.appendingPathComponent("herdall-reply-\(UUID().uuidString)")
        self.root = root
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        try "token".write(to: root.appendingPathComponent("auth.token"), atomically: true, encoding: .utf8)
        let port = try XCTUnwrap(listener.port?.rawValue)
        try #"{"pid":1,"port":\#(port),"version":"1","daemon_epoch":"e"}"#.write(to: root.appendingPathComponent("runtime.json"), atomically: true, encoding: .utf8)
        let client = LocalHerdallClient(herdallRoot: root)
        XCTAssertEqual(client.resolvePort(), Int(port))
        return client
    }

    private func http(_ status: String, _ headers: String = "", _ body: String) -> String {
        "HTTP/1.1 \(status)\r\n\(headers)Content-Length: \(body.utf8.count)\r\nConnection: close\r\n\r\n\(body)"
    }

    private func problem(_ client: LocalHerdallClient) async -> LocalClientError? {
        do {
            _ = try await client.replyIdleSession(sessionKey: "claude:a", text: "Go on")
            return nil
        } catch { return error as? LocalClientError }
    }

    func testAnAcceptedReplySaysWhereItWent() async throws {
        let body = #"{"ok":true,"agent":"claude","launched":"","delivery":"open_session"}"#
        let reply = try await client(answering: http("200 OK", "", body)).replyIdleSession(sessionKey: "claude:a", text: "Go on")
        XCTAssertEqual(reply.delivery, "open_session")
    }

    func testARefusalKeepsTheCodeFromItsHeader() async throws {
        let refused = http("409 Conflict", "x-herdall-error-code: reply_refused\r\n", "the agent did not take the message")
        guard case .httpError(409, _, code: "reply_refused") = await problem(try await client(answering: refused)) else {
            return XCTFail("the code is missing")
        }
    }

    func testALostConnectionIsUnconfirmedNotUnsent() async throws {
        guard case .replyUnconfirmed = await problem(try await client(answering: nil)) else {
            return XCTFail("a reply that may have arrived must not ask to be sent again")
        }
    }
}
