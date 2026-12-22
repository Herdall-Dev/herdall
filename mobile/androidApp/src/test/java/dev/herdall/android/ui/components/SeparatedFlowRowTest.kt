package dev.herdall.android.ui.components

import kotlin.test.Test
import kotlin.test.assertEquals

class SeparatedFlowRowTest {
    @Test
    fun itemsShareOneLineWhenTheyFit() {
        // 100 + gap 6 + separator 4 + gap 6 + 80 = 196 <= 200.
        val slots = separatedFlowSlots(widths = listOf(100, 80), separatorWidth = 4, gap = 6, lineWidth = 200)
        assertEquals(listOf(FlowSlot(0, 0, null), FlowSlot(0, 116, 106)), slots)
    }

    @Test
    fun itemThatDoesNotFitStartsANewLineWithoutASeparator() {
        // Header case: subtitle at its natural width plus readings overflow, so the readings move under it.
        val slots = separatedFlowSlots(widths = listOf(150, 180), separatorWidth = 4, gap = 6, lineWidth = 320)
        assertEquals(listOf(FlowSlot(0, 0, null), FlowSlot(1, 0, null)), slots)
    }

    @Test
    fun fullWidthLeadingItemPushesEveryFollowerDown() {
        // A subtitle wider than the line is capped at the line width; it is never squeezed by the readings.
        val slots = separatedFlowSlots(widths = listOf(320, 10), separatorWidth = null, gap = 8, lineWidth = 320)
        assertEquals(listOf(FlowSlot(0, 0, null), FlowSlot(1, 0, null)), slots)
    }

    @Test
    fun readingsWrapWindowByWindowAndKeepSeparatorsOnlyBetweenNeighbours() {
        // "5h 76% (2h 14m)" · "7d 58% (3d 6h)" · "Monthly spend 64% (12d)" in 290px.
        val slots = separatedFlowSlots(widths = listOf(110, 105, 170), separatorWidth = 5, gap = 5, lineWidth = 290)
        assertEquals(
            listOf(FlowSlot(0, 0, null), FlowSlot(0, 125, 115), FlowSlot(1, 0, null)),
            slots,
        )
    }

    @Test
    fun noSeparatorMeansOnlyTheGapBetweenItems() {
        val slots = separatedFlowSlots(widths = listOf(40, 40, 40), separatorWidth = null, gap = 10, lineWidth = 140)
        assertEquals(listOf(FlowSlot(0, 0, null), FlowSlot(0, 50, null), FlowSlot(0, 100, null)), slots)
    }

    @Test
    fun lineBreakingDoesNotOverflowNearIntMax() {
        val slots = separatedFlowSlots(
            widths = listOf(Int.MAX_VALUE / 2, Int.MAX_VALUE / 2, 10),
            separatorWidth = 3,
            gap = 6,
            lineWidth = Int.MAX_VALUE,
        )
        assertEquals(listOf(0, 1, 1), slots.map { it.line })
    }
}
