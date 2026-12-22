package dev.herdall.shared.controller

import dev.herdall.shared.crypto.IosDataCrypto
import dev.herdall.shared.crypto.IosPlatformCryptoAdapter
import dev.herdall.shared.storage.IosKeychainHostStore

object IosHerdallFactory {
    fun createController(crypto: IosDataCrypto): HerdallController = HerdallController(
        storage = IosKeychainHostStore(),
        crypto = IosPlatformCryptoAdapter(crypto),
    )
}
