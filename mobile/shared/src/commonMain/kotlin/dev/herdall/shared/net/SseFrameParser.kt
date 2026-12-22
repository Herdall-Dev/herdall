package dev.herdall.shared.net

data class SseFrame(
    val id: String? = null,
    val event: String? = null,
    val data: String,
)

/**
 * Primitive byte-buffered SSE frame parser that decodes UTF-8 only on complete `\n`-delimited lines,
 * preventing corruption when multi-byte UTF-8 characters (`→`, Turkish letters, emoji) split
 * across TCP/TLS chunks, while enforcing a bounded frame cap to avoid OOM on malformed streams.
 */
class SseFrameParser(
    private val maxFrameBytes: Int = 2 * 1024 * 1024,
) {
    private var buf = ByteArray(4096)
    private var len = 0
    private var currentId: String? = null
    private var currentEvent: String? = null
    private val dataLines = mutableListOf<String>()
    private var currentFrameChars = 0

    fun feed(chunk: ByteArray, length: Int = chunk.size): List<SseFrame> {
        if (length <= 0) return emptyList()
        if (len + length > maxFrameBytes) {
            resetCurrentFrame()
            len = 0
            return emptyList()
        }
        ensureCapacity(len + length)
        chunk.copyInto(buf, destinationOffset = len, startIndex = 0, endIndex = length)
        len += length

        val frames = mutableListOf<SseFrame>()
        var cursor = 0
        while (cursor < len) {
            var nlIdx = -1
            for (i in cursor until len) {
                if (buf[i] == '\n'.code.toByte()) {
                    nlIdx = i
                    break
                }
            }
            if (nlIdx < 0) break

            val endIdx = if (nlIdx > cursor && buf[nlIdx - 1] == '\r'.code.toByte()) nlIdx - 1 else nlIdx
            val line = buf.decodeToString(startIndex = cursor, endIndex = endIdx)
            cursor = nlIdx + 1

            if (line.isEmpty()) {
                if (dataLines.isNotEmpty()) {
                    frames.add(
                        SseFrame(
                            id = currentId,
                            event = currentEvent,
                            data = dataLines.joinToString("\n"),
                        )
                    )
                }
                resetCurrentFrame()
            } else if (line.startsWith(':')) {
                // Keep-alive comment; ignore
            } else if (line.startsWith("id:")) {
                currentId = line.removePrefix("id:").trim()
            } else if (line.startsWith("event:")) {
                currentEvent = line.removePrefix("event:").trim()
            } else if (line.startsWith("data:")) {
                val payload = line.removePrefix("data:")
                val value = if (payload.startsWith(' ')) payload.substring(1) else payload
                currentFrameChars += value.length
                if (currentFrameChars <= maxFrameBytes) {
                    dataLines.add(value)
                } else {
                    resetCurrentFrame()
                }
            }
        }

        if (cursor > 0) {
            val remaining = len - cursor
            if (remaining > 0) {
                buf.copyInto(buf, destinationOffset = 0, startIndex = cursor, endIndex = len)
            }
            len = remaining
        }
        return frames
    }

    private fun resetCurrentFrame() {
        dataLines.clear()
        currentId = null
        currentEvent = null
        currentFrameChars = 0
    }

    private fun ensureCapacity(needed: Int) {
        if (needed <= buf.size) return
        var next = buf.size
        while (next < needed) next *= 2
        buf = buf.copyOf(next)
    }
}
