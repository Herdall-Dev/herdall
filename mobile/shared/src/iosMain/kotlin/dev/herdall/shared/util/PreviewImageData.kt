package dev.herdall.shared.util

import dev.herdall.shared.model.PreviewImage
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.usePinned
import platform.Foundation.NSData
import platform.Foundation.create

/** The file as it is on the computer, for `CGImageSource`. */
@OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)
fun PreviewImage.toNSData(): NSData =
    if (bytes.isEmpty()) NSData()
    else bytes.usePinned { NSData.create(bytes = it.addressOf(0), length = bytes.size.toULong()) }
