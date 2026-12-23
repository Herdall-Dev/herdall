package dev.herdall.android.service

import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.model.InboxRow
import dev.herdall.shared.model.InboxSection

/**
 * What the Live Update and the home screen widget show: how many need somebody, failed or work, and
 * whose move is next. Built from the same sections as the list, so the numbers always agree.
 */
data class AgentsGlance(
    val needsYou: Int,
    val failed: Int,
    val working: Int,
    /** Unmuted rows in the order of the list. */
    val rows: List<InboxRow>,
) {
    val isEmpty: Boolean
        get() = needsYou + failed + working == 0

    /** The state the whole glance is in. */
    val section: InboxSection
        get() = when {
            needsYou > 0 -> InboxSection.NEEDS_YOU
            failed > 0 -> InboxSection.FAILED
            else -> InboxSection.WORKING
        }

    /** Rows that wait for somebody. They change what is urgent; working rows do not. */
    val urgentKeys: Set<String>
        get() = rows.filter { it.section != InboxSection.WORKING }
            .mapTo(mutableSetOf()) { "${it.sessionKey}:${it.section}:${it.sinceMs}" }

    companion object {
        fun of(mission: MissionControlUiState, nowMs: Long): AgentsGlance {
            // Seen results only move finished sessions, and those are not part of the glance.
            val groups = mission.inboxSections(emptyMap(), nowMs).associateBy { it.section }
            fun rows(section: InboxSection) = groups[section]?.rows.orEmpty().filterNot { it.isMuted }
            val needsYou = rows(InboxSection.NEEDS_YOU)
            val failed = rows(InboxSection.FAILED)
            val working = rows(InboxSection.WORKING)
            return AgentsGlance(needsYou.size, failed.size, working.size, needsYou + failed + working)
        }
    }
}
