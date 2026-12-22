import CryptoKit
import Foundation
import HerdallShared
import Security

/// Apple CryptoKit implementation of KMP's `IosDataCrypto` bridge.
/// Strictly returns `ciphertext + tag` (NEVER `.combined`) and exact 65-byte SEC1 P-256 keys.
final class IosPlatformCrypto: NSObject, IosDataCrypto {
    func encryptAesGcm(key: Data, nonce: Data, plaintext: Data, aad: Data) -> Data {
        guard key.count == 32, nonce.count == 12 else { return Data() }
        do {
            let symKey = SymmetricKey(data: key)
            let gcmNonce = try AES.GCM.Nonce(data: nonce)
            let sealed = try AES.GCM.seal(plaintext, using: symKey, nonce: gcmNonce, authenticating: aad)
            var out = Data(capacity: sealed.ciphertext.count + sealed.tag.count)
            out.append(sealed.ciphertext)
            out.append(sealed.tag)
            return out
        } catch {
            return Data()
        }
    }

    func decryptAesGcm(key: Data, nonce: Data, ciphertextAndTag: Data, aad: Data) -> Data? {
        guard key.count == 32, nonce.count == 12, ciphertextAndTag.count >= 16 else { return nil }
        do {
            let symKey = SymmetricKey(data: key)
            let gcmNonce = try AES.GCM.Nonce(data: nonce)
            let ctLen = ciphertextAndTag.count - 16
            let ciphertext = ciphertextAndTag.prefix(ctLen)
            let tag = ciphertextAndTag.suffix(16)
            let box = try AES.GCM.SealedBox(nonce: gcmNonce, ciphertext: ciphertext, tag: tag)
            return try AES.GCM.open(box, using: symKey, authenticating: aad)
        } catch {
            return nil
        }
    }

    func hmacSha256(key: Data, data: Data) -> Data {
        let symKey = SymmetricKey(data: key)
        let mac = HMAC<SHA256>.authenticationCode(for: data, using: symKey)
        return Data(mac)
    }

    func hkdfSha256(ikm: Data, salt: Data, info: Data, length: Int32) -> Data {
        let outLen = Int(length)
        guard outLen > 0 else { return Data() }
        let derived = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: SymmetricKey(data: ikm),
            salt: salt,
            info: info,
            outputByteCount: outLen
        )
        return derived.withUnsafeBytes { Data($0) }
    }

    func sha256(data: Data) -> Data {
        Data(SHA256.hash(data: data))
    }

    func randomBytes(length: Int32) -> Data {
        let count = Int(length)
        guard count > 0 else { return Data() }
        var bytes = [UInt8](repeating: 0, count: count)
        let status = SecRandomCopyBytes(kSecRandomDefault, count, &bytes)
        if status == errSecSuccess {
            return Data(bytes)
        }
        return Data((0..<count).map { _ in UInt8.random(in: 0...255) })
    }

    func generateP256PrivateKey() -> Data {
        P256.KeyAgreement.PrivateKey().rawRepresentation
    }

    func p256PublicKey65(privateKey: Data) -> Data {
        guard let priv = try? P256.KeyAgreement.PrivateKey(rawRepresentation: privateKey) else {
            return Data()
        }
        var sec1 = Data(capacity: 65)
        sec1.append(0x04)
        sec1.append(priv.publicKey.rawRepresentation)
        return sec1
    }

    func ecdhP256(privateKey: Data, peerPublicKey65: Data) -> Data? {
        guard peerPublicKey65.count == 65, peerPublicKey65.first == 0x04 else { return nil }
        guard let priv = try? P256.KeyAgreement.PrivateKey(rawRepresentation: privateKey),
              let peer = try? P256.KeyAgreement.PublicKey(rawRepresentation: peerPublicKey65.dropFirst()),
              let secret = try? priv.sharedSecretFromKeyAgreement(with: peer)
        else {
            return nil
        }
        return secret.withUnsafeBytes { Data($0) }
    }
}
