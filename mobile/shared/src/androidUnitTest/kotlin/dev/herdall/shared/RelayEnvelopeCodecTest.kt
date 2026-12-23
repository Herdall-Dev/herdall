package dev.herdall.shared

import dev.herdall.shared.crypto.AndroidPlatformCrypto
import dev.herdall.shared.relay.Base64Url
import dev.herdall.shared.relay.ClientSessionCipher
import dev.herdall.shared.relay.RelayEnvelopeCodec
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class RelayEnvelopeCodecTest {
    private val crypto = AndroidPlatformCrypto()

    @Test
    fun matchesRustDeterministicCrossLanguageVectorsBitForBit() {
        val hostSecret = "vector_host_secret_0123456789abcdefghijklmnop"
        val deviceId = "dev_vector01"
        val e2eeKey = ByteArray(32) { 0x11 }
        val ecdhSs = ByteArray(32) { 0x22 }
        val cNonce = ByteArray(32) { 0x33 }
        val hNonce = ByteArray(32) { 0x44 }
        val cPub = ByteArray(65) { 0x55 }.apply { this[0] = 0x04 }
        val hPub = ByteArray(65) { 0x66 }.apply { this[0] = 0x04 }
        val fp = ByteArray(32) { 0x77 }
        val code = "PAIR_CODE_VECTOR_1234"

        val roomId = RelayEnvelopeCodec.deriveRoomId(crypto, hostSecret)
        val gateKey = RelayEnvelopeCodec.deriveRoomGateKey(crypto, hostSecret)
        val revProof = RelayEnvelopeCodec.computeRevocationProof(crypto, e2eeKey, roomId, deviceId)
        val cMac = RelayEnvelopeCodec.computeClientInitMac(crypto, e2eeKey, roomId, deviceId, cNonce, cPub)
        val hMac = RelayEnvelopeCodec.computeHostInitMac(crypto, e2eeKey, roomId, deviceId, cNonce, cPub, hNonce, hPub)
        val keys = RelayEnvelopeCodec.deriveSessionKeys(crypto, e2eeKey, ecdhSs, roomId, deviceId, cNonce, hNonce)

        assertEquals("WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0", roomId)
        assertEquals("NwVoTuN1wJNLLQ3L67pr4lv28W0b0qHFDNhhH1_WSUQ", Base64Url.encode(gateKey))
        assertEquals("j1NRJ-tVNwRURtOh7--Y3OcJ7UwF0PPGTsLf8OxsoMI", revProof)
        assertEquals("MZ2jfxUljwTJVo05wYUgXUlbrZCXjswB78PGiBx2X6s", Base64Url.encode(cMac))
        assertEquals("vVRbQEf0isSG6hc5fvgpB8py2ZYAbXTIkFUZOdTnKw4", Base64Url.encode(hMac))
        assertEquals("cc3QE2p5nn72Fd3Squ7j0Lri6428rHuIzrcP8THszlU", Base64Url.encode(keys.sessionId))
        assertEquals("JwkHstnEKHVwSmzgWqzdBVRWEtcpi8CeKQljx7k8--g", Base64Url.encode(keys.keyC2h))
        assertEquals("dh0EUgdNC6U93WlaSidGFKnPHlz0sn67QVeqfdczMgo", Base64Url.encode(keys.keyH2c))

        val frameC2h = RelayEnvelopeCodec.encryptSessionFrameRaw(
            crypto = crypto,
            key32 = keys.keyC2h,
            sessionId32 = keys.sessionId,
            roomId = roomId,
            deviceId = deviceId,
            dir = RelayEnvelopeCodec.DIR_C2H,
            dirStr = "c2h",
            seq = 1L,
            plaintext = """{"t":"hello","include_ended":true}""".encodeToByteArray(),
        )
        assertEquals(
            "AQAAAAAAAAAB2g1VbvZpYpxSsU3hGrbiB_KjjfNRK1kdCWuUceZCWQpFqlzXRwyT-XN-PQKGswuZDn4",
            Base64Url.encode(frameC2h),
        )

        val pairReqNonce = ByteArray(12) { 0x88.toByte() }
        val pairReqCt = RelayEnvelopeCodec.encryptPairRequest(
            crypto = crypto,
            code = code,
            fpBytes32 = fp,
            roomId = roomId,
            cPub65 = cPub,
            nonce12 = pairReqNonce,
            plaintext = """{"t":"pair_exchange"}""".encodeToByteArray(),
        )
        assertEquals(
            "Nhg-QjawLrVq7yPp4R0oLZPGuonzoW-FRANpFJx7spq_LvOHbg",
            Base64Url.encode(pairReqCt),
        )

        val pairRespNonce = ByteArray(12) { 0x99.toByte() }
        val rustPairRespCt = Base64Url.decode("vlA0TdNNoX_Zi4NpCXf5d22LDgZcYQgOBmFLqFNSIVziv3PzBNZmFgBdtbE")!!
        val decryptedPairResp = RelayEnvelopeCodec.decryptPairResponse(
            crypto = crypto,
            ecdhSs32 = ecdhSs,
            code = code,
            fpBytes32 = fp,
            roomId = roomId,
            cPub65 = cPub,
            hPub65 = hPub,
            nonce12 = pairRespNonce,
            ctAndTag = rustPairRespCt,
        )
        assertNotNull(decryptedPairResp)
        assertEquals("""{"device_id":"dev_vector01"}""", decryptedPairResp.decodeToString())

        val fcmNonce = ByteArray(12) { 0xAA.toByte() }
        val fcmEnv = RelayEnvelopeCodec.encryptFcmEnvelopeWithNonce(
            crypto = crypto,
            e2eeKey32 = e2eeKey,
            deviceId = deviceId,
            nonce12 = fcmNonce,
            plaintext = """{"title":"Claude","body":"Ready"}""".encodeToByteArray(),
        )
        assertEquals(
            "AaqqqqqqqqqqqqqqqhSykWai9BO60okXJ7CcKwz8IVXfY_iPHITDA1kAs-KUSmmu3sruxhn8MEO_ctRIuAY",
            fcmEnv,
        )
        val decryptedFcm = RelayEnvelopeCodec.decryptFcmEnvelopeRaw(crypto, e2eeKey, deviceId, fcmEnv)
        assertNotNull(decryptedFcm)
        assertEquals("""{"title":"Claude","body":"Ready"}""", decryptedFcm.decodeToString())
    }

    @Test
    fun p256Sec1Uncompressed65AndEcdhSymmetryHoldAcrossManyKeypairs() {
        // Exercises 33-byte signed BigInteger coordinates (~50% probability per coordinate) across 25 pairs!
        repeat(25) {
            val a = crypto.generateP256KeyPair()
            val b = crypto.generateP256KeyPair()
            assertEquals(65, a.publicKeyUncompressed65.size)
            assertEquals(0x04.toByte(), a.publicKeyUncompressed65[0])
            assertEquals(65, b.publicKeyUncompressed65.size)
            assertEquals(0x04.toByte(), b.publicKeyUncompressed65[0])

            val ssAb = crypto.ecdhP256(a.privateKeyBytes, b.publicKeyUncompressed65)
            val ssBa = crypto.ecdhP256(b.privateKeyBytes, a.publicKeyUncompressed65)
            assertNotNull(ssAb)
            assertNotNull(ssBa)
            assertEquals(32, ssAb.size)
            assertContentEquals(ssAb, ssBa)
        }
    }

    @Test
    fun clientSessionCipherRejectsReplayAndTampering() {
        val e2eeKey = ByteArray(32) { 0x5A }
        val ss = ByteArray(32) { 0x3C }
        val cNonce = ByteArray(32) { 0x01 }
        val hNonce = ByteArray(32) { 0x02 }
        val roomId = "WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0"
        val deviceId = "dev_replay"
        val keys = RelayEnvelopeCodec.deriveSessionKeys(crypto, e2eeKey, ss, roomId, deviceId, cNonce, hNonce)
        val cipher = ClientSessionCipher(crypto, roomId, deviceId, keys)

        val h2c1 = Base64Url.encode(
            RelayEnvelopeCodec.encryptSessionFrameRaw(
                crypto, keys.keyH2c, keys.sessionId, roomId, deviceId,
                RelayEnvelopeCodec.DIR_H2C, "h2c", 1L, """{"t":"a2ui"}""".encodeToByteArray(),
            )
        )
        assertEquals("""{"t":"a2ui"}""", cipher.decryptH2cB64(h2c1)?.decodeToString())
        // Replay seq=1 rejected
        assertNull(cipher.decryptH2cB64(h2c1))

        // Android FCM typed payload roundtrip + wrong key returns null
        val payloadJson = """{"title":"Claude · Needs approval","body":"Allow tool?","session_key":"claude:1","status":"waiting_input","since_ms":12345,"is_completion":false}"""
        val env = RelayEnvelopeCodec.encryptFcmEnvelopeWithNonce(
            crypto, e2eeKey, deviceId, ByteArray(12) { 0x07 }, payloadJson.encodeToByteArray(),
        )
        val decoded = RelayEnvelopeCodec.decryptAndroidFcmPayload(
            crypto, Base64Url.encode(e2eeKey), deviceId, env,
        )
        assertNotNull(decoded)
        assertEquals("claude:1", decoded.sessionKey)
        assertEquals(12345L, decoded.sinceMs)
        assertTrue(!decoded.isCompletion)
        assertNull(
            RelayEnvelopeCodec.decryptAndroidFcmPayload(
                crypto, Base64Url.encode(ByteArray(32) { 0x99.toByte() }), deviceId, env,
            )
        )
    }

    @Test
    fun lowLimitAlertKeepsTheFieldsTheAppBuildsItsTextFrom() {
        val e2eeKey = ByteArray(32) { 0x2C }
        val deviceId = "dev_fcm_quota"
        val json = """{"title":"Claude: 24% left","body":"5-hour limit. Resets at 16:40.","session_key":"","status":"quota_low.claude.5h","since_ms":1800000000000,"is_completion":true,"agent":"claude","host_name":"studio-mac","room_id":"room","kind":"quota_low","quota_window":"5h","remaining_pct":24,"resets_at_ms":1800007200000}"""
        val envelope = RelayEnvelopeCodec.encryptFcmEnvelopeWithNonce(
            crypto, e2eeKey, deviceId, ByteArray(12) { 0x31 }, json.encodeToByteArray(),
        )
        val payload = RelayEnvelopeCodec.decryptAndroidFcmPayload(crypto, Base64Url.encode(e2eeKey), deviceId, envelope)
        assertNotNull(payload)
        assertEquals("quota_low", payload.kind)
        assertEquals("5h", payload.quotaWindow)
        assertEquals(24, payload.remainingPct)
        assertEquals(1800007200000L, payload.resetsAtMs)
    }

    @Test
    fun androidFcmAlertPayloadEncryptDecryptRoundTripsOptionalBrandFieldsAndLegacyJson() {
        val e2eeKey = ByteArray(32) { 0x6B }
        val keyB64 = Base64Url.encode(e2eeKey)
        val deviceId = "dev_fcm_brand"

        val enrichedJson = """{"title":"herdall · Approve","body":"cargo test","session_key":"grok:c1","status":"waiting_input","since_ms":1800000000001,"is_completion":false,"gate_id":"g_1","payload_digest":"dig_1","agent":"grok","surface":"ide","harness_name":"Cursor","subtitle":"Cursor"}"""
        val enrichedEnv = RelayEnvelopeCodec.encryptFcmEnvelopeWithNonce(
            crypto, e2eeKey, deviceId, ByteArray(12) { 0x21 }, enrichedJson.encodeToByteArray(),
        )
        val enriched = RelayEnvelopeCodec.decryptAndroidFcmPayload(crypto, keyB64, deviceId, enrichedEnv)
        assertNotNull(enriched)
        assertEquals("herdall · Approve", enriched.title)
        assertEquals("cargo test", enriched.body)
        assertEquals("grok:c1", enriched.sessionKey)
        assertEquals("waiting_input", enriched.status)
        assertEquals(1800000000001L, enriched.sinceMs)
        assertEquals(false, enriched.isCompletion)
        assertEquals("g_1", enriched.gateId)
        assertEquals("dig_1", enriched.payloadDigest)
        assertEquals("grok", enriched.agent)
        assertEquals("ide", enriched.surface)
        assertEquals("Cursor", enriched.harnessName)
        assertEquals("Cursor", enriched.subtitle)

        // Legacy payload without optional brand fields + explicit null on defaulted boolean coerces cleanly
        val legacyJson = """{"title":"herdall · Done (2m 15s)","body":"1 file updated","session_key":"claude:s1","status":"idle","since_ms":1800000000002,"is_completion":null}"""
        val legacyEnv = RelayEnvelopeCodec.encryptFcmEnvelopeWithNonce(
            crypto, e2eeKey, deviceId, ByteArray(12) { 0x22 }, legacyJson.encodeToByteArray(),
        )
        val legacy = RelayEnvelopeCodec.decryptAndroidFcmPayload(crypto, keyB64, deviceId, legacyEnv)
        assertNotNull(legacy)
        assertEquals(false, legacy.isCompletion)
        assertNull(legacy.gateId)
        assertNull(legacy.payloadDigest)
        assertNull(legacy.agent)
        assertNull(legacy.surface)
        assertNull(legacy.harnessName)
        assertNull(legacy.subtitle)
    }
}
