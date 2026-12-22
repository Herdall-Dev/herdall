package dev.herdall.shared

import dev.herdall.shared.net.SseFrameParser
import kotlin.test.Test
import kotlin.test.assertEquals

class SseFrameParserTest {
    @Test
    fun parsesSplitUtf8ChunksAndIdsWithoutCorruption() {
        val parser = SseFrameParser()
        val raw = ":keep-alive\n\nevent: updateDataModel\nid: 7\ndata: {\"msg\":\"Edit → Türkçe 🚀\"}\n\n"
            .encodeToByteArray()

        // Feed 2 bytes at a time to split multi-byte UTF-8 characters across chunk boundaries!
        val frames = mutableListOf<dev.herdall.shared.net.SseFrame>()
        var i = 0
        while (i < raw.size) {
            val end = minOf(i + 2, raw.size)
            frames.addAll(parser.feed(raw.copyOfRange(i, end)))
            i = end
        }

        assertEquals(1, frames.size)
        assertEquals("7", frames[0].id)
        assertEquals("updateDataModel", frames[0].event)
        assertEquals("{\"msg\":\"Edit → Türkçe 🚀\"}", frames[0].data)
    }
}
