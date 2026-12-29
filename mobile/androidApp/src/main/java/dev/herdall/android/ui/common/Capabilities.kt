package dev.herdall.android.ui.common

import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.SessionSnapshot

/** Notes can be sent and turns can be paused. */
internal val HostCapabilities.canPause: Boolean
    get() = steeringEnabled && canSteer

/** Older computers do not send the setting; then the request itself tells. */
internal val HostCapabilities.canPreview: Boolean
    get() = !filePreviewMode.equals("off", ignoreCase = true)

/** What can be done with [session]. One that runs in the cloud can only be watched, also when a computer lists it. */
internal fun HostCapabilities.forSession(session: SessionSnapshot): HostCapabilities =
    if (session.cloud == null) this else HostCapabilities(filePreviewMode = "off")

/** The page where a cloud session goes on, only when it is safe to hand to another app. */
internal val SessionSnapshot.cloudPage: String?
    get() = cloud?.url?.takeIf { url ->
        url.startsWith("https://") && url.none { it.isWhitespace() || it.isISOControl() }
    }
