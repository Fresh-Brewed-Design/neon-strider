package com.freshbreweddesign.neonstrider.deck

import android.content.Context

/** The real flavor's engine: neon-core, with the phone's Bluetooth link. */
fun createDeckGateway(context: Context): DeckGateway = CoreDeckGateway(context)
