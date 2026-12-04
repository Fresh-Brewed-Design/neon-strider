package com.freshbreweddesign.neonstrider.deck

/** The mock flavor's engine: fake snapshots, no native library. */
fun createDeckGateway(): DeckGateway = MockDeckGateway()
