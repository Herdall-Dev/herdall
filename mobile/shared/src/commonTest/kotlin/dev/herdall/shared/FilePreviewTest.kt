package dev.herdall.shared

import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.crypto.P256KeyPair
import dev.herdall.shared.crypto.PlatformCrypto
import dev.herdall.shared.demo.DemoMissionData
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.FilePreviewRequest
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HealthResponse
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.DirectProbeResult
import dev.herdall.shared.net.HerdallClient
import dev.herdall.shared.net.PushTokensRequest
import dev.herdall.shared.net.SseFrame
import dev.herdall.shared.relay.RelaySessionHandle
import dev.herdall.shared.relay.RelayStreamClient
import dev.herdall.shared.storage.HostConfigStorage
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class FilePreviewTest {

    private val wireJson = Json {
        ignoreUnknownKeys = true
        isLenient = true
        encodeDefaults = true
        coerceInputValues = true
    }

    private class InMemoryStorage(private var cfg: PairedHostConfig? = null) : HostConfigStorage {
        override fun load(): PairedHostConfig? = cfg
        override fun save(config: PairedHostConfig) {
            cfg = config
        }
        override fun clear() {
            cfg = null
        }
    }

    private fun dummyCrypto(): PlatformCrypto = object : PlatformCrypto {
        override fun randomBytes(count: Int) = ByteArray(count) { 1 }
        override fun sha256(data: ByteArray) = ByteArray(32) { 2 }
        override fun hmacSha256(key: ByteArray, data: ByteArray) = ByteArray(32) { 3 }
        override fun hkdfSha256(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int) = ByteArray(length) { 4 }
        override fun encryptAesGcm(key: ByteArray, nonce: ByteArray, plaintext: ByteArray, aad: ByteArray) = plaintext
        override fun decryptAesGcm(key: ByteArray, nonce: ByteArray, ciphertextAndTag: ByteArray, aad: ByteArray) = ciphertextAndTag
        override fun generateP256KeyPair() = P256KeyPair(ByteArray(32) { 5 }, ByteArray(65) { 6 })
        override fun ecdhP256(privateKeyBytes: ByteArray, peerPublicKey65: ByteArray) = ByteArray(32) { 7 }
    }

    private open class StubRelayHandle : RelaySessionHandle {
        override suspend fun sendDetailWatch(sessionKey: String?) = true
        override suspend fun sendAction(surfaceId: String?, function: String, sessionKey: String) = Result.success(Unit)
        override suspend fun sendPushTokens(request: PushTokensRequest) = Result.success(Unit)
        override suspend fun sendGateDecision(
            gateId: String,
            payloadDigest: String,
            decision: GateDecision,
            reason: String?,
            answers: Map<String, String>?,
            rememberForSession: Boolean,
        ) = Result.success(Unit)
        override suspend fun sendSteeringEnqueue(sessionKey: String, mode: SteeringMode, text: String) = Result.success(Unit)
        override suspend fun sendSteeringCancel(sessionKey: String, noteId: String?) = Result.success(Unit)
        override suspend fun sendSteeringBrake(sessionKey: String, reason: String?) = Result.success(Unit)
        override suspend fun sendInboxChunk(
            transferId: String,
            sessionKey: String,
            chunkIndex: Int,
            totalChunks: Int,
            dataB64: String,
            caption: String?,
        ) = Result.success(Unit)
        override suspend fun sendHandoffLaunch(sessionKey: String, targetAgent: AgentKind) = Result.success(Unit)
        override suspend fun fetchHandoff(sessionKey: String?, targetAgent: AgentKind?) =
            Result.failure<HandoffResponse>(IllegalStateException("unused"))
        override suspend fun fetchFilePreview(sessionKey: String, path: String, mode: String): FilePreviewResponse =
            FilePreviewResponse(ok = false, path = path, errorCode = "unused")
    }

    private fun testPairedConfig(withRelay: Boolean = false): PairedHostConfig = PairedHostConfig(
        hostName = "Test-Mac",
        hosts = listOf("192.168.1.50"),
        tlsPort = 7338,
        fingerprintB64Url = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        deviceId = "dev-fp-1",
        deviceToken = "tok-fp-1",
        e2eeKeyB64Url = if (withRelay) "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB" else null,
        relayUrl = if (withRelay) "https://relay.example.test" else null,
        roomId = if (withRelay) "room-fp-1" else null,
        clientTicket = if (withRelay) "ticket-fp-1" else null,
    )

    @Test
    fun decodesFilePreviewResponseVariantsAndEncodesRequest() {
        val reqJson = wireJson.encodeToString(FilePreviewRequest(path = "src/file_preview.rs", mode = "diff"))
        assertTrue(reqJson.contains("\"path\":\"src/file_preview.rs\""))
        assertTrue(reqJson.contains("\"mode\":\"diff\""))

        val defaultReq = FilePreviewRequest(path = "README.md")
        assertEquals("auto", defaultReq.mode)

        // 1. Success response
        val okPayload = """
            {
              "ok": true,
              "path": "src/file_preview.rs",
              "display_name": "file_preview.rs",
              "file_class": "repo",
              "active_mode": "diff",
              "available_modes": ["diff", "content"],
              "language": "diff",
              "content": "--- a/src/file_preview.rs\n+++ b/src/file_preview.rs\n",
              "truncated": false,
              "original_bytes": 4096
            }
        """.trimIndent()
        val okResp = wireJson.decodeFromString<FilePreviewResponse>(okPayload)
        assertTrue(okResp.ok)
        assertEquals("src/file_preview.rs", okResp.path)
        assertEquals("file_preview.rs", okResp.displayName)
        assertEquals("repo", okResp.fileClass)
        assertEquals("diff", okResp.activeMode)
        assertEquals(listOf("diff", "content"), okResp.availableModes)
        assertEquals("diff", okResp.language)
        assertTrue(okResp.content?.contains("+++ b/src/file_preview.rs") == true)
        assertFalse(okResp.truncated)
        assertEquals(4096L, okResp.originalBytes)
        assertNull(okResp.errorCode)
        assertNull(okResp.errorMessage)

        // 2. Truncated response
        val truncPayload = """
            {
              "ok": true,
              "path": "docs/large.md",
              "display_name": "large.md",
              "file_class": "repo",
              "active_mode": "content",
              "available_modes": ["content"],
              "language": "markdown",
              "content": "# Large",
              "truncated": true,
              "original_bytes": 262144
            }
        """.trimIndent()
        val truncResp = wireJson.decodeFromString<FilePreviewResponse>(truncPayload)
        assertTrue(truncResp.ok)
        assertTrue(truncResp.truncated)
        assertEquals(262144L, truncResp.originalBytes)

        // 3. Error response
        val errPayload = """
            {
              "ok": false,
              "path": ".env",
              "display_name": ".env",
              "file_class": "repo",
              "active_mode": "content",
              "available_modes": [],
              "error_code": "blocked_sensitive",
              "error_message": "Sensitive files cannot be previewed remotely."
            }
        """.trimIndent()
        val errResp = wireJson.decodeFromString<FilePreviewResponse>(errPayload)
        assertFalse(errResp.ok)
        assertEquals("blocked_sensitive", errResp.errorCode)
        assertEquals("Sensitive files cannot be previewed remotely.", errResp.errorMessage)
        assertNull(errResp.content)

        // 4. Minimal / legacy missing optional fields
        val minimalResp = wireJson.decodeFromString<FilePreviewResponse>("""{"ok":false}""")
        assertFalse(minimalResp.ok)
        assertEquals("", minimalResp.path)
        assertEquals("", minimalResp.displayName)
        assertEquals("repo", minimalResp.fileClass)
        assertEquals("content", minimalResp.activeMode)
        assertTrue(minimalResp.availableModes.isEmpty())
        assertFalse(minimalResp.truncated)
        assertNull(minimalResp.originalBytes)
    }

    @Test
    fun decodesHostCapabilitiesAndHealthResponseWithAndWithoutFilePreviewMode() {
        // Legacy daemon omits file_preview_mode -> MUST decode as null
        val legacyCaps = wireJson.decodeFromString<HostCapabilities>(
            """{"gate_enabled":true,"can_approve":true,"inbox_enabled":true}"""
        )
        assertTrue(legacyCaps.gateEnabled)
        assertNull(legacyCaps.filePreviewMode)

        val legacyHealth = wireJson.decodeFromString<HealthResponse>(
            """{"ok":true,"daemon_epoch":"ep1","version":"0.1.0","gate_enabled":true}"""
        )
        assertNull(legacyHealth.filePreviewMode)
        assertFalse(legacyHealth.filePreviewRemoteEnabled)
        assertNull(legacyHealth.toHostCapabilities().filePreviewMode)

        // Modern daemon includes file_preview_mode
        val modernCaps = wireJson.decodeFromString<HostCapabilities>(
            """{"gate_enabled":true,"file_preview_mode":"artifacts_only"}"""
        )
        assertEquals("artifacts_only", modernCaps.filePreviewMode)

        val modernHealth = wireJson.decodeFromString<HealthResponse>(
            """{"ok":true,"daemon_epoch":"ep2","version":"0.2.0","file_preview_mode":"all_touched","file_preview_remote_enabled":true}"""
        )
        assertEquals("all_touched", modernHealth.filePreviewMode)
        assertTrue(modernHealth.filePreviewRemoteEnabled)
        assertEquals("all_touched", modernHealth.toHostCapabilities().filePreviewMode)
    }

    @Test
    fun controllerShortCircuitsOldDaemonWhenFilePreviewModeIsNull() = runBlocking {
        var networkCalled = false
        val client = object : HerdallClient() {
            override suspend fun fetchFilePreview(
                config: PairedHostConfig,
                host: String,
                sessionKey: String,
                path: String,
                mode: String,
            ): Result<FilePreviewResponse> {
                networkCalled = true
                return Result.success(FilePreviewResponse(ok = true, path = path))
            }
        }
        val controller = HerdallController(
            storage = InMemoryStorage(testPairedConfig()),
            client = client,
        )
        assertNull(controller.hostCapabilities.value.filePreviewMode)

        val resp = controller.fetchFilePreview(
            sessionKey = "claude:1",
            path = "/Users/alice/.gemini/antigravity-cli/brain/9a7b8c9d-1234-4abc-9def-0123456789ab/spec.md",
            mode = "auto",
        )
        assertFalse(networkCalled, "Old daemon short-circuit must not invoke network transport")
        assertFalse(resp.ok)
        assertEquals("unsupported_daemon", resp.errorCode)
        assertEquals("Update Herdall on your Mac to preview files.", resp.errorMessage)
        assertEquals("spec.md", resp.displayName)
        assertEquals("artifact", resp.fileClass)
        controller.destroy()
    }

    @Test
    fun controllerDispatchesDirectAndRelayFilePreviews() = runBlocking {
        // 1. Direct LAN transport
        val directConnected = CompletableDeferred<Unit>()
        var capturedSession: String? = null
        var capturedPath: String? = null
        var capturedMode: String? = null
        val directClient = object : HerdallClient() {
            override suspend fun probeHealth(config: PairedHostConfig, host: String, timeoutMs: Long): DirectProbeResult =
                DirectProbeResult.Reachable(
                    host = host,
                    capabilities = HostCapabilities(filePreviewMode = "all_touched"),
                )

            override suspend fun streamA2ui(
                config: PairedHostConfig,
                host: String,
                includeEnded: Boolean,
                detailSession: String?,
                lastEventId: String?,
                connectWatchdogMs: Long,
                onConnected: () -> Unit,
                onFrame: suspend (SseFrame) -> Unit,
            ) {
                onConnected()
                directConnected.complete(Unit)
                delay(10_000L)
            }

            override suspend fun fetchFilePreview(
                config: PairedHostConfig,
                host: String,
                sessionKey: String,
                path: String,
                mode: String,
            ): Result<FilePreviewResponse> {
                capturedSession = sessionKey
                capturedPath = path
                capturedMode = mode
                return Result.success(
                    FilePreviewResponse(
                        ok = true,
                        path = path,
                        displayName = "main.rs",
                        fileClass = "repo",
                        activeMode = "diff",
                        availableModes = listOf("diff", "content"),
                        language = "diff",
                        content = "+fn hello() {}",
                    )
                )
            }
        }

        val directController = HerdallController(
            storage = InMemoryStorage(testPairedConfig(withRelay = false)),
            client = directClient,
        )
        directController.start()
        directConnected.await()

        val directResp = directController.fetchFilePreview("claude:42", "src/main.rs", "diff")
        assertTrue(directResp.ok)
        assertEquals("claude:42", capturedSession)
        assertEquals("src/main.rs", capturedPath)
        assertEquals("diff", capturedMode)
        assertEquals("+fn hello() {}", directResp.content)
        directController.destroy()

        // 2. Relay transport
        val relayReady = CompletableDeferred<Unit>()
        var relayCapturedPath: String? = null
        val offlineDirect = object : HerdallClient() {
            override suspend fun probeHealth(config: PairedHostConfig, host: String, timeoutMs: Long) =
                DirectProbeResult.Unreachable("lan_down")
        }
        val fakeRelay = object : RelayStreamClient(dummyCrypto()) {
            override suspend fun streamOverRelay(
                config: PairedHostConfig,
                includeEnded: Boolean,
                getDetailSession: () -> String?,
                onHostOffline: () -> Unit,
                onSessionReady: (RelaySessionHandle) -> Unit,
                onA2uiRawJson: (String) -> Unit,
                onCapabilities: (HostCapabilities) -> Unit,
            ) {
                onCapabilities(HostCapabilities(filePreviewMode = "artifacts_only"))
                onSessionReady(object : StubRelayHandle() {
                    override suspend fun fetchFilePreview(
                        sessionKey: String,
                        path: String,
                        mode: String,
                    ): FilePreviewResponse {
                        relayCapturedPath = path
                        return FilePreviewResponse(
                            ok = true,
                            path = path,
                            displayName = "plan.md",
                            fileClass = "plan",
                            activeMode = "content",
                            availableModes = listOf("content"),
                            language = "markdown",
                            content = "# Plan",
                        )
                    }
                })
                relayReady.complete(Unit)
                delay(10_000L)
            }
        }
        val relayController = HerdallController(
            storage = InMemoryStorage(testPairedConfig(withRelay = true)),
            client = offlineDirect,
            crypto = dummyCrypto(),
            relayClient = fakeRelay,
        )
        relayController.start()
        relayReady.await()

        val relayResp = relayController.fetchFilePreview("claude:99", "/Users/a/.claude/plans/plan.md", "auto")
        assertTrue(relayResp.ok)
        assertEquals("/Users/a/.claude/plans/plan.md", relayCapturedPath)
        assertEquals("# Plan", relayResp.content)
        relayController.destroy()
    }

    @Test
    fun controllerHandlesDeviceRevocationDuringDirectPreview() = runBlocking {
        val directConnected = CompletableDeferred<Unit>()
        val revokingClient = object : HerdallClient() {
            override suspend fun probeHealth(config: PairedHostConfig, host: String, timeoutMs: Long): DirectProbeResult =
                DirectProbeResult.Reachable(
                    host = host,
                    capabilities = HostCapabilities(filePreviewMode = "all_touched"),
                )

            override suspend fun streamA2ui(
                config: PairedHostConfig,
                host: String,
                includeEnded: Boolean,
                detailSession: String?,
                lastEventId: String?,
                connectWatchdogMs: Long,
                onConnected: () -> Unit,
                onFrame: suspend (SseFrame) -> Unit,
            ) {
                onConnected()
                directConnected.complete(Unit)
                delay(10_000L)
            }

            override suspend fun fetchFilePreview(
                config: PairedHostConfig,
                host: String,
                sessionKey: String,
                path: String,
                mode: String,
            ): Result<FilePreviewResponse> = Result.failure(DeviceRevokedException())
        }
        val controller = HerdallController(
            storage = InMemoryStorage(testPairedConfig(withRelay = false)),
            client = revokingClient,
        )
        controller.start()
        directConnected.await()

        val resp = controller.fetchFilePreview("claude:1", "src/main.rs", "auto")
        assertFalse(resp.ok)
        assertEquals("device_revoked", resp.errorCode)
        assertTrue(controller.connectionState.value is ConnectionState.Revoked)
        controller.destroy()
    }

    @Test
    fun demoModeEnablesFilePreviewAndServesAllThreeSyntheticFixtures() = runBlocking {
        val controller = HerdallController(storage = InMemoryStorage())
        controller.enterDemoMode()

        assertEquals("all_touched", controller.hostCapabilities.value.filePreviewMode)

        val herdall = controller.missionState.value.sessions["demo:herdall"]
        assertNotNull(herdall)
        val checklistPath = "~/.gemini/antigravity-cli/brain/9a7b8c9d-1234-4abc-9def-0123456789ab/release-checklist.md"
        val prototypePath = "docs/prototypes/2026-12-10-phase1-instrument-prototype.html"
        val rustPath = "src/file_preview.rs"

        assertTrue(checklistPath in herdall.filesTouched)
        assertTrue(prototypePath in herdall.filesTouched)
        assertTrue(rustPath in herdall.filesTouched)

        // 1. Markdown artifact
        val md = controller.fetchFilePreview("demo:herdall", checklistPath, "auto")
        assertTrue(md.ok)
        assertEquals("release-checklist.md", md.displayName)
        assertEquals("artifact", md.fileClass)
        assertEquals("content", md.activeMode)
        assertEquals(listOf("content"), md.availableModes)
        assertEquals("markdown", md.language)
        assertTrue(md.content?.contains("#") == true)

        // 2. HTML prototype (default content + explicit diff)
        val htmlContent = controller.fetchFilePreview("demo:herdall", prototypePath, "auto")
        assertTrue(htmlContent.ok)
        assertEquals("2026-12-10-phase1-instrument-prototype.html", htmlContent.displayName)
        assertEquals("repo", htmlContent.fileClass)
        assertEquals("content", htmlContent.activeMode)
        assertEquals(listOf("content", "diff"), htmlContent.availableModes)
        assertEquals("html", htmlContent.language)
        assertTrue(htmlContent.content?.contains("<!DOCTYPE html>", ignoreCase = true) == true)

        val htmlDiff = controller.fetchFilePreview("demo:herdall", prototypePath, "diff")
        assertTrue(htmlDiff.ok)
        assertEquals("diff", htmlDiff.activeMode)
        assertEquals("diff", htmlDiff.language)
        assertTrue(htmlDiff.content?.contains("@@") == true)

        // 3. Rust source (default diff + explicit content)
        val rsDiff = controller.fetchFilePreview("demo:herdall", rustPath, "auto")
        assertTrue(rsDiff.ok)
        assertEquals("file_preview.rs", rsDiff.displayName)
        assertEquals("repo", rsDiff.fileClass)
        assertEquals("diff", rsDiff.activeMode)
        assertEquals(listOf("diff", "content"), rsDiff.availableModes)
        assertEquals("diff", rsDiff.language)
        assertTrue(rsDiff.content?.contains("@@") == true)

        val rsContent = controller.fetchFilePreview("demo:herdall", rustPath, "content")
        assertTrue(rsContent.ok)
        assertEquals("content", rsContent.activeMode)
        assertEquals("rust", rsContent.language)
        assertTrue(rsContent.content?.contains("pub struct FilePreview") == true)

        // Direct DemoMissionData helper also returns a valid fallback for other demo files
        val other = DemoMissionData.previewFor("src/webhooks/retry.rs", "auto")
        assertTrue(other.ok)
        assertEquals("retry.rs", other.displayName)

        controller.destroy()
    }
}
