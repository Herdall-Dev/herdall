package dev.herdall.android.ui.common

import dev.herdall.shared.model.HostCapabilities

/** Notes can be sent and turns can be paused. */
internal val HostCapabilities.canPause: Boolean
    get() = steeringEnabled && canSteer

/** Older computers do not send the setting; then the request itself tells. */
internal val HostCapabilities.canPreview: Boolean
    get() = !filePreviewMode.equals("off", ignoreCase = true)
