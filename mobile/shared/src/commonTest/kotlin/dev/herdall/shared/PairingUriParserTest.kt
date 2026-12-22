package dev.herdall.shared

import dev.herdall.shared.model.PairingUriParser
import dev.herdall.shared.model.TransportKind
import dev.herdall.shared.model.classifyTransport
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class PairingUriParserTest {
    @Test
    fun parsesMultiHostUriAndPercentDecodesHostName() {
        val uri =
            "herdall://pair?v=1&h=192.168.1.42,Alexs-MacBook-Pro.local,100.88.12.5&p=7338&fp=L_W6KabfRChazSlR7qUubykeTSynNPd3YQfoaFshYRE&c=8S9IjfC-CJUzhzkQrZzNFQ&n=Alex%27s%20MacBook"
        val parsed = PairingUriParser.parse(uri).getOrThrow()

        assertEquals(
            listOf("192.168.1.42", "Alexs-MacBook-Pro.local", "100.88.12.5"),
            parsed.hosts,
        )
        assertEquals(7338, parsed.port)
        assertEquals("L_W6KabfRChazSlR7qUubykeTSynNPd3YQfoaFshYRE", parsed.fingerprintB64Url)
        assertEquals("8S9IjfC-CJUzhzkQrZzNFQ", parsed.code)
        assertEquals("Alex's MacBook", parsed.hostName)

        assertEquals(TransportKind.LAN, classifyTransport("192.168.1.42"))
        assertEquals(TransportKind.TAILSCALE, classifyTransport("100.88.12.5"))
        assertEquals(TransportKind.TAILSCALE, classifyTransport("mac.tail1234.ts.net"))
        assertEquals(TransportKind.LOOPBACK, classifyTransport("127.0.0.1"))
    }

    @Test
    fun rejectsMalformedOrUnsupportedPairingUris() {
        assertTrue(PairingUriParser.parse("https://example.com").isFailure)
        assertTrue(PairingUriParser.parse("herdall://pair?v=2&h=1.2.3.4&p=7338&fp=${"a".repeat(43)}&c=12345678").isFailure)
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=&p=7338&fp=${"a".repeat(43)}&c=12345678").isFailure)
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=1.2.3.4&p=99999&fp=${"a".repeat(43)}&c=12345678").isFailure)
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=1.2.3.4&p=7338&fp=short&c=12345678").isFailure)
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=evil.com@1.2.3.4&p=7338&fp=${"a".repeat(43)}&c=12345678").isFailure)
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=1.2.3.4/path&p=7338&fp=${"a".repeat(43)}&c=12345678").isFailure)
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=1.2.3.4&p=7338&fp=${"a".repeat(35)}&c=12345678").isFailure)
    }

    @Test
    fun decodesRawAndPercentEncodedUtf8HostNamesWithoutTruncation() {
        val rawUtf8Uri =
            "herdall://pair?v=1&h=192.168.1.42&p=7338&fp=L_W6KabfRChazSlR7qUubykeTSynNPd3YQfoaFshYRE&c=8S9IjfC-CJUzhzkQrZzNFQ&n=Alex'in%20MacBook'u%20%E2%80%94%20Şüğ"
        val parsed = PairingUriParser.parse(rawUtf8Uri).getOrThrow()
        assertEquals("Alex'in MacBook'u — Şüğ", parsed.hostName)
    }

    @Test
    fun parsesOptionalRelayParamsAllOrNoneAndRedactsSecrets() {
        val fp = "L_W6KabfRChazSlR7qUubykeTSynNPd3YQfoaFshYRE"
        val rid = "WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0"
        val pt = "eyJ2IjoxfQ.${"A".repeat(43)}"
        val valid = "herdall://pair?v=1&h=192.168.1.42&p=7338&fp=$fp&c=8S9IjfC-CJUzhzkQrZzNFQ&n=Mac&r=https%3A%2F%2Frelay.herdall.dev%2F&rid=$rid&pt=$pt"
        val parsed = PairingUriParser.parse(valid).getOrThrow()
        assertTrue(parsed.hasRelay)
        assertEquals("https://relay.herdall.dev", parsed.relayUrl)
        assertEquals(rid, parsed.roomId)
        assertEquals(pt, parsed.pairingTicket)
        assertTrue(!parsed.toString().contains(pt))
        assertTrue(!parsed.toString().contains("8S9IjfC-CJUzhzkQrZzNFQ"))

        // Partial relay params rejected (all-or-none!)
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=192.168.1.42&p=7338&fp=$fp&c=8S9IjfC-CJUzhzkQrZzNFQ&r=https%3A%2F%2Frelay.herdall.dev").isFailure)
        // Non-HTTPS relay rejected by default
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=192.168.1.42&p=7338&fp=$fp&c=8S9IjfC-CJUzhzkQrZzNFQ&r=http%3A%2F%2F127.0.0.1%3A8787&rid=$rid&pt=$pt").isFailure)
        // Explicit allowLoopbackHttp works for tests
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&h=192.168.1.42&p=7338&fp=$fp&c=8S9IjfC-CJUzhzkQrZzNFQ&r=http%3A%2F%2F127.0.0.1%3A8787&rid=$rid&pt=$pt", allowLoopbackHttp = true).isSuccess)
    }

    @Test
    fun parsesRelayOnlyHeadlessVpsUriWithoutHostsOrPort() {
        val fp = "L_W6KabfRChazSlR7qUubykeTSynNPd3YQfoaFshYRE"
        val rid = "WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0"
        val pt = "eyJ2IjoxfQ.${"A".repeat(43)}"
        val vpsUri = "herdall://pair?v=1&fp=$fp&c=8S9IjfC-CJUzhzkQrZzNFQ&n=prod-vps-01&r=https%3A%2F%2Frelay.herdall.dev&rid=$rid&pt=$pt"
        val parsed = PairingUriParser.parse(vpsUri).getOrThrow()
        assertTrue(parsed.hasRelay)
        assertTrue(parsed.hosts.isEmpty())
        assertEquals(0, parsed.port)
        assertEquals("prod-vps-01", parsed.hostName)
        assertEquals(fp, parsed.fingerprintB64Url)
        assertEquals(rid, parsed.roomId)

        // Missing h/p WITHOUT relay params must still be rejected
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&fp=$fp&c=8S9IjfC-CJUzhzkQrZzNFQ&n=bad").isFailure)
        // Relay-only URI with invalid fp must still be rejected
        assertTrue(PairingUriParser.parse("herdall://pair?v=1&fp=short&c=8S9IjfC-CJUzhzkQrZzNFQ&r=https%3A%2F%2Frelay.herdall.dev&rid=$rid&pt=$pt").isFailure)
    }
}
