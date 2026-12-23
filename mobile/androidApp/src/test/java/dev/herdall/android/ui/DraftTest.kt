package dev.herdall.android.ui

import androidx.compose.runtime.saveable.SaverScope
import dev.herdall.android.MessageDraft
import dev.herdall.android.edited
import dev.herdall.android.ui.session.RequestDraft
import dev.herdall.android.ui.session.isAsking
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.GateQuestionItem
import dev.herdall.shared.model.GateQuestionOption
import dev.herdall.shared.model.MessageBoxKind
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.WaitingState
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class DraftTest {
    private fun question(multi: Boolean) = GateQuestionItem(
        question = "Which checks?",
        multiSelect = multi,
        options = listOf("Unit tests", "Lint").map { GateQuestionOption(label = it) },
    )

    @Test
    fun writtenTextIsOneMoreAnswerWhereSeveralAreAllowed() {
        val draft = RequestDraft()
        val questions = listOf(question(multi = true))
        assertNull(draft.answers(questions))
        draft.toggle(0, "Lint", multi = true)
        draft.toggle(0, "Unit tests", multi = true)
        draft.write(0, " also the typecheck ")
        assertEquals(mapOf("Which checks?" to "Unit tests, Lint, also the typecheck"), draft.answers(questions))
        draft.toggle(0, "Lint", multi = true)
        draft.toggle(0, "Unit tests", multi = true)
        assertEquals(mapOf("Which checks?" to "also the typecheck"), draft.answers(questions))
    }

    @Test
    fun writtenTextReplacesASinglePick() {
        val draft = RequestDraft()
        draft.toggle(0, "Lint", multi = false)
        draft.write(0, "Neither")
        assertEquals(mapOf("Which checks?" to "Neither"), draft.answers(listOf(question(multi = false))))
    }

    @Test
    fun aDraftSurvivesTurningThePhone() {
        val draft = RequestDraft().apply {
            allowForSession = true
            toggle(1, "Lint", multi = true)
            write(0, "Yes")
        }
        val saved = with(RequestDraft.Saver) { SaverScope { true }.save(draft) }
        val back = RequestDraft.Saver.restore(checkNotNull(saved))!!
        assertTrue(back.allowForSession)
        assertEquals(setOf("Lint"), back.labels(1))
        assertEquals("Yes", back.text(0))
    }

    @Test
    fun aNoteThatWouldNowStartATurnIsRecognised() {
        val note = (null as MessageDraft?).edited("keep the API", MessageBoxKind.RUNNING_NOTE)!!
        assertFalse(note.isNowReply(MessageBoxKind.RUNNING_NOTE))
        assertTrue(note.isNowReply(MessageBoxKind.REPLY))
        // Going on typing does not hide it; starting over does.
        assertTrue(note.edited("keep the API stable", MessageBoxKind.REPLY)!!.isNowReply(MessageBoxKind.REPLY))
        assertNull(note.edited("", MessageBoxKind.REPLY))
        assertFalse(null.edited("Thanks", MessageBoxKind.REPLY)!!.isNowReply(MessageBoxKind.REPLY))
    }

    @Test
    fun anAnswerIsOnlyForTheRequestThatIsOpen() {
        val gate = PendingGateInfo(gateId = "a", payloadDigest = "1")
        val session = SessionSnapshot(
            sessionKey = "s",
            agent = AgentKind.CLAUDE,
            projectName = "shop",
            status = SessionStatus.WAITING_INPUT,
            waiting = WaitingState(gate = gate),
        )
        assertTrue(session.isAsking(gate))
        assertFalse(session.isAsking(gate.copy(gateId = "b")))
        assertFalse(session.isAsking(gate.copy(payloadDigest = "2")))
        assertFalse(session.copy(waiting = null).isAsking(gate))
    }
}
