package com.freshbreweddesign.neonstrider.deck

import android.content.Context

/** The mock flavor's engine: fake snapshots, no native library, no radio. */
@Suppress("UNUSED_PARAMETER")
fun createDeckGateway(context: Context? = null): DeckGateway = MockDeckGateway(ticking = true)
