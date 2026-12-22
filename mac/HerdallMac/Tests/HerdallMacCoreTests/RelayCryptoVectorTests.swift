import CryptoKit
import Foundation
import HerdallMacCore
import XCTest

final class RelayCryptoVectorTests: XCTestCase {
    private func b64url(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    private func decodeB64url(_ s: String) -> Data {
        var std = s.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        let rem = std.count % 4
        if rem > 0 { std += String(repeating: "=", count: 4 - rem) }
        return Data(base64Encoded: std)!
    }

    private func encodeAad(_ parts: [Data]) -> Data {
        var out = Data()
        for p in parts {
            let len = UInt16(p.count).bigEndian
            withUnsafeBytes(of: len) { out.append(contentsOf: $0) }
            out.append(p)
        }
        return out
    }

    private func aesGcmEncrypt(key: Data, nonce: Data, plaintext: Data, aad: Data) throws -> Data {
        let sealed = try AES.GCM.seal(
            plaintext,
            using: SymmetricKey(data: key),
            nonce: try AES.GCM.Nonce(data: nonce),
            authenticating: aad
        )
        var out = Data(capacity: sealed.ciphertext.count + sealed.tag.count)
        out.append(sealed.ciphertext)
        out.append(sealed.tag)
        return out
    }

    private func aesGcmDecrypt(key: Data, nonce: Data, ciphertextAndTag: Data, aad: Data) throws -> Data {
        let ct = ciphertextAndTag.prefix(ciphertextAndTag.count - 16)
        let tag = ciphertextAndTag.suffix(16)
        let box = try AES.GCM.SealedBox(nonce: try AES.GCM.Nonce(data: nonce), ciphertext: ct, tag: tag)
        return try AES.GCM.open(box, using: SymmetricKey(data: key), authenticating: aad)
    }

    func testAppleCryptoKitMatchesRustDeterministicVectorsBitForBit() throws {
        let hostSecret = "vector_host_secret_0123456789abcdefghijklmnop"
        let deviceId = "dev_vector01"
        let e2eeKey = Data(repeating: 0x11, count: 32)
        let ecdhSs = Data(repeating: 0x22, count: 32)
        let cNonce = Data(repeating: 0x33, count: 32)
        let hNonce = Data(repeating: 0x44, count: 32)
        var cPub = Data(repeating: 0x55, count: 65); cPub[0] = 0x04
        var hPub = Data(repeating: 0x66, count: 65); hPub[0] = 0x04
        let fp = Data(repeating: 0x77, count: 32)
        let code = "PAIR_CODE_VECTOR_1234"

        let roomId = b64url(Data(SHA256.hash(data: Data("herdall-room-v1|\(hostSecret)".utf8))))
        XCTAssertEqual(roomId, "WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0")

        let gateKey = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: SymmetricKey(data: Data(hostSecret.utf8)),
            salt: Data(),
            info: Data("herdall-relay-gate-v1".utf8),
            outputByteCount: 32
        ).withUnsafeBytes { Data($0) }
        XCTAssertEqual(b64url(gateKey), "NwVoTuN1wJNLLQ3L67pr4lv28W0b0qHFDNhhH1_WSUQ")

        let revProof = b64url(Data(HMAC<SHA256>.authenticationCode(
            for: Data("herdall-revoked-v1|\(roomId)|\(deviceId)".utf8),
            using: SymmetricKey(data: e2eeKey)
        )))
        XCTAssertEqual(revProof, "j1NRJ-tVNwRURtOh7--Y3OcJ7UwF0PPGTsLf8OxsoMI")

        let cMac = Data(HMAC<SHA256>.authenticationCode(
            for: encodeAad([Data("c2h-init".utf8), Data(roomId.utf8), Data(deviceId.utf8), cNonce, cPub]),
            using: SymmetricKey(data: e2eeKey)
        ))
        XCTAssertEqual(b64url(cMac), "MZ2jfxUljwTJVo05wYUgXUlbrZCXjswB78PGiBx2X6s")

        let hMac = Data(HMAC<SHA256>.authenticationCode(
            for: encodeAad([Data("h2c-init".utf8), Data(roomId.utf8), Data(deviceId.utf8), cNonce, cPub, hNonce, hPub]),
            using: SymmetricKey(data: e2eeKey)
        ))
        XCTAssertEqual(b64url(hMac), "vVRbQEf0isSG6hc5fvgpB8py2ZYAbXTIkFUZOdTnKw4")

        let salt = cNonce + hNonce
        let sessionId = Data(SHA256.hash(data: salt))
        XCTAssertEqual(b64url(sessionId), "cc3QE2p5nn72Fd3Squ7j0Lri6428rHuIzrcP8THszlU")

        let ikm = e2eeKey + ecdhSs
        let keyC2h = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: SymmetricKey(data: ikm),
            salt: salt,
            info: encodeAad([Data("herdall-sess-v1".utf8), Data(roomId.utf8), Data(deviceId.utf8), Data("c2h".utf8)]),
            outputByteCount: 32
        ).withUnsafeBytes { Data($0) }
        let keyH2c = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: SymmetricKey(data: ikm),
            salt: salt,
            info: encodeAad([Data("herdall-sess-v1".utf8), Data(roomId.utf8), Data(deviceId.utf8), Data("h2c".utf8)]),
            outputByteCount: 32
        ).withUnsafeBytes { Data($0) }
        XCTAssertEqual(b64url(keyC2h), "JwkHstnEKHVwSmzgWqzdBVRWEtcpi8CeKQljx7k8--g")
        XCTAssertEqual(b64url(keyH2c), "dh0EUgdNC6U93WlaSidGFKnPHlz0sn67QVeqfdczMgo")

        var seqBe = Data(); var s1 = UInt64(1).bigEndian; withUnsafeBytes(of: &s1) { seqBe.append(contentsOf: $0) }
        var dirBe = Data(); var d1 = UInt32(1).bigEndian; withUnsafeBytes(of: &d1) { dirBe.append(contentsOf: $0) }
        let frameAad = encodeAad([Data("herdall-e2ee-v1".utf8), sessionId, Data(roomId.utf8), Data(deviceId.utf8), Data("c2h".utf8), seqBe])
        let frameCt = try aesGcmEncrypt(key: keyC2h, nonce: dirBe + seqBe, plaintext: Data(#"{"t":"hello","include_ended":true}"#.utf8), aad: frameAad)
        var frameBin = Data([0x01]); frameBin.append(seqBe); frameBin.append(frameCt)
        XCTAssertEqual(b64url(frameBin), "AQAAAAAAAAAB2g1VbvZpYpxSsU3hGrbiB_KjjfNRK1kdCWuUceZCWQpFqlzXRwyT-XN-PQKGswuZDn4")

        // Remote pairing response decrypt against Rust vector
        let pairRespKey = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: SymmetricKey(data: ecdhSs + Data(code.utf8)),
            salt: fp + cPub + hPub,
            info: Data("herdall-pair-resp-v1".utf8),
            outputByteCount: 32
        ).withUnsafeBytes { Data($0) }
        let pairRespAad = encodeAad([Data("herdall-pair-resp-v1".utf8), Data(roomId.utf8), cPub, hPub])
        let rustRespCt = decodeB64url("vlA0TdNNoX_Zi4NpCXf5d22LDgZcYQgOBmFLqFNSIVziv3PzBNZmFgBdtbE")
        let decryptedPairResp = try aesGcmDecrypt(key: pairRespKey, nonce: Data(repeating: 0x99, count: 12), ciphertextAndTag: rustRespCt, aad: pairRespAad)
        XCTAssertEqual(String(data: decryptedPairResp, encoding: .utf8), #"{"device_id":"dev_vector01"}"#)

        // Live CryptoKit P-256 65-byte SEC1 ECDH symmetry
        let a = P256.KeyAgreement.PrivateKey()
        let b = P256.KeyAgreement.PrivateKey()
        let aSec1 = Data([0x04]) + a.publicKey.rawRepresentation
        let bSec1 = Data([0x04]) + b.publicKey.rawRepresentation
        XCTAssertEqual(aSec1.count, 65)
        XCTAssertEqual(bSec1.count, 65)
        let ss1 = try a.sharedSecretFromKeyAgreement(with: try P256.KeyAgreement.PublicKey(rawRepresentation: bSec1.dropFirst())).withUnsafeBytes { Data($0) }
        let ss2 = try b.sharedSecretFromKeyAgreement(with: try P256.KeyAgreement.PublicKey(rawRepresentation: aSec1.dropFirst())).withUnsafeBytes { Data($0) }
        XCTAssertEqual(ss1, ss2)
        XCTAssertEqual(ss1.count, 32)
    }

    func testRelayStatusResponseDecoding() throws {
        let json = #"{"enabled":true,"url":"https://relay.herdall.dev","connected":true,"remote_clients":2,"push_privacy_mode":false,"using_custom_url":false,"room_id":"WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0"}"#
        let decoded = try JSONDecoder().decode(RelayStatusResponse.self, from: Data(json.utf8))
        XCTAssertTrue(decoded.enabled)
        XCTAssertTrue(decoded.connected)
        XCTAssertEqual(decoded.remoteClients, 2)
        XCTAssertFalse(decoded.pushPrivacyMode)
    }
}
