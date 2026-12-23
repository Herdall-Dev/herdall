package dev.herdall.shared

import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.demo.DemoMissionData
import dev.herdall.shared.model.FilePreviewImagePart
import dev.herdall.shared.model.FilePreviewRequest
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.imageSize
import dev.herdall.shared.model.loadPreview
import dev.herdall.shared.relay.Base64Url
import dev.herdall.shared.storage.InMemoryHostConfigStorage
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class PreviewImageTest {
    private fun png(width: Int, height: Int, size: Int = 700): ByteArray {
        val bytes = ByteArray(size) { (it * 31).toByte() }
        byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52).copyInto(bytes)
        for (i in 0..3) {
            bytes[16 + i] = (width ushr (24 - 8 * i)).toByte()
            bytes[20 + i] = (height ushr (24 - 8 * i)).toByte()
        }
        return bytes
    }

    private fun standardBase64(bytes: ByteArray): String {
        val url = Base64Url.encode(bytes).replace('-', '+').replace('_', '/')
        return url + "=".repeat((4 - url.length % 4) % 4)
    }

    /** A computer whose file may change; answers as `src/file_preview.rs` does. */
    private inner class Computer(var file: ByteArray?, var tag: String = "a", val partSize: Int = 256) {
        val asked = mutableListOf<Pair<Long, String?>>()
        var beforeAnswer: (Int) -> Unit = {}

        fun answer(offset: Long, wanted: String?): FilePreviewResponse {
            asked += offset to wanted
            beforeAnswer(asked.size)
            val bytes = file ?: return FilePreviewResponse(path = "a.png", errorCode = "not_found")
            if (offset > 0 && wanted != tag) return FilePreviewResponse(path = "a.png", errorCode = "file_changed")
            val end = minOf(offset.toInt() + partSize, bytes.size)
            return FilePreviewResponse(
                ok = true,
                path = "a.png",
                availableModes = listOf("content"),
                image = FilePreviewImagePart("image/png", bytes.size.toLong(), tag, offset, standardBase64(bytes.copyOfRange(offset.toInt(), end))),
            )
        }
    }

    @Test
    fun putsTheImageTogetherFromItsParts() = runTest {
        val file = png(640, 480)
        val computer = Computer(file)
        val result = loadPreview(computer::answer)
        val image = assertNotNull(result.image)
        assertContentEquals(file, image.bytes)
        assertEquals("image/png", image.mediaType)
        assertEquals(640 to 480, image.width to image.height)
        assertTrue(result.response.ok)
        assertNull(result.response.image)
        assertEquals(listOf(0L to null, 256L to "a", 512L to "a"), computer.asked)
    }

    @Test
    fun startsAgainOnceWhenTheFileChanges() = runTest {
        val newer = png(10, 20, 600)
        val once = Computer(png(640, 480))
        once.beforeAnswer = { if (it == 2) { once.file = newer; once.tag = "b" } }
        assertContentEquals(newer, assertNotNull(loadPreview(once::answer).image).bytes)

        val always = Computer(png(640, 480))
        always.beforeAnswer = { always.tag = "tag$it" }
        val given = loadPreview(always::answer)
        assertNull(given.image)
        assertEquals("file_changed", given.response.errorCode)
        assertEquals(4, always.asked.size)
    }

    @Test
    fun textAndProblemsPassThrough() = runTest {
        val text = FilePreviewResponse(ok = true, path = "a.md", content = "# A")
        assertEquals(text, loadPreview { _, _ -> text }.response)
        val old = FilePreviewResponse(path = "a.png", errorCode = "binary_file")
        assertEquals("binary_file", loadPreview { _, _ -> old }.response.errorCode)

        val deleted = Computer(png(640, 480))
        deleted.beforeAnswer = { if (it == 2) deleted.file = null }
        assertEquals("not_found", loadPreview(deleted::answer).response.errorCode)
    }

    @Test
    fun refusesWhatWouldFillTheMemory() = runTest {
        suspend fun code(file: ByteArray) = loadPreview(Computer(file)::answer).let { assertNull(it.image); it.response.errorCode }
        assertEquals("image_too_many_pixels", code(png(60_000, 60_000)))
        assertEquals("image_too_many_pixels", code(png(1_000_000, 1)))
        assertEquals("image_damaged", code(png(0, 10)))
        assertEquals("image_damaged", code(png(-1, 10)))

        fun part(total: Long, data: String) = FilePreviewResponse(ok = true, image = FilePreviewImagePart("image/png", total, "a", 0L, data))
        assertEquals("image_too_large", loadPreview { _, _ -> part(5L * 1024 * 1024 + 1, "AAAA") }.response.errorCode)
        assertEquals("image_damaged", loadPreview { _, _ -> part(2L, "AAAA") }.response.errorCode)
        assertEquals("image_damaged", loadPreview { _, _ -> part(20L, "") }.response.errorCode)
        assertEquals("image_damaged", loadPreview { _, _ -> part(20L, "?!") }.response.errorCode)
        assertEquals("image_damaged", loadPreview { _, _ -> part(0L, "AAAA") }.response.errorCode)
    }

    @Test
    fun readsTheSizeOfEveryKind() {
        fun bytes(vararg values: Int) = ByteArray(values.size) { values[it].toByte() }
        assertEquals(300 to 5, imageSize("GIF89a".encodeToByteArray() + bytes(0x2C, 0x01, 5, 0)))
        // JPEG: an EXIF segment, then the frame with height before width.
        assertEquals(
            640 to 480,
            imageSize(bytes(0xFF, 0xD8, 0xFF, 0xE1, 0, 4, 1, 2, 0xFF, 0xC2, 0, 17, 8, 0x01, 0xE0, 0x02, 0x80, 3, 0)),
        )
        val riff = "RIFF".encodeToByteArray() + bytes(0, 0, 0, 0) + "WEBP".encodeToByteArray()
        assertEquals(
            800 to 600,
            imageSize(riff + "VP8X".encodeToByteArray() + bytes(10, 0, 0, 0, 0, 0, 0, 0, 0x1F, 0x03, 0, 0x57, 0x02, 0)),
        )
        assertEquals(
            800 to 600,
            imageSize(riff + "VP8 ".encodeToByteArray() + bytes(0, 0, 0, 0, 0, 0, 0, 0x9D, 1, 0x2A, 0x20, 0x03, 0x58, 0x02)),
        )
        // VP8L: 14 bits of width - 1, then 14 bits of height - 1.
        val bits = 799 or (599 shl 14)
        assertEquals(
            800 to 600,
            imageSize(
                riff + "VP8L".encodeToByteArray() +
                    bytes(0, 0, 0, 0, 0x2F, bits and 0xFF, (bits ushr 8) and 0xFF, (bits ushr 16) and 0xFF, bits ushr 24, 0, 0, 0, 0, 0),
            ),
        )
        for (broken in listOf(ByteArray(0), bytes(0xFF, 0xD8, 0xFF, 0xC0), bytes(0xFF, 0xD8, 0xFF, 0xD9, 0, 0, 0, 0, 0, 0, 0), "GIF89a".encodeToByteArray(), riff)) {
            assertNull(imageSize(broken))
        }
    }

    @Test
    fun aTextRequestIsWhatItAlwaysWas() {
        val json = Json { encodeDefaults = true }
        assertEquals("""{"path":"a.md","mode":"auto"}""", json.encodeToString(FilePreviewRequest("a.md")))
        assertEquals(
            """{"path":"a.png","mode":"auto","accept_images":true,"image_offset":245760,"image_tag":"0011"}""",
            json.encodeToString(FilePreviewRequest("a.png", acceptImages = true, imageOffset = 245_760L, imageTag = "0011")),
        )
    }

    @Test
    fun theDemoHasOneImage() = runTest {
        val controller = HerdallController(InMemoryHostConfigStorage())
        controller.enterDemoMode()
        val path = "public/hero.png"
        assertTrue(path in assertNotNull(controller.missionState.value.sessions[DemoMissionData.LANDING_KEY]).filesTouched)
        val shown = controller.fetchFilePreviewWithImage(DemoMissionData.LANDING_KEY, path)
        assertTrue(shown.response.ok)
        assertEquals(listOf("content"), shown.response.availableModes)
        assertEquals(480 to 270, shown.image?.let { it.width to it.height })
        assertEquals("binary_file", controller.fetchFilePreview(DemoMissionData.LANDING_KEY, path).errorCode)
        assertNotNull(controller.fetchFilePreviewWithImage(DemoMissionData.DOCS_KEY, "docs/install.md").response.content)
        controller.destroy()
    }
}
