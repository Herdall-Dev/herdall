package dev.herdall.shared.util

internal expect class PlatformLock() {
    fun <T> withLock(block: () -> T): T
}
