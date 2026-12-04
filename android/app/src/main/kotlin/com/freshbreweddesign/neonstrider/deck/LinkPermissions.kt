package com.freshbreweddesign.neonstrider.deck

import android.Manifest
import android.os.Build

/** Where a set of runtime permissions stands, for the screen that asks. */
enum class PermissionState {
    GRANTED,

    /** Never asked in this run: explain, then ask. */
    NOT_ASKED,

    /** Refused once; Android will ask again. */
    DENIED,

    /** Refused for good: only Android settings can allow it now. */
    BLOCKED,
}

/**
 * The permissions the phone link needs, and how their answers map to a
 * state. Pure, so the rules run on the JVM.
 */
object LinkPermissions {
    /**
     * Android 12 and later: Nearby devices (BLUETOOTH_SCAN, declared
     * neverForLocation, and BLUETOOTH_CONNECT). Android 11 and older have no
     * such permission and find Bluetooth devices only with location access.
     */
    fun radio(sdk: Int = Build.VERSION.SDK_INT): List<String> =
        if (sdk >= Build.VERSION_CODES.S) {
            listOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT)
        } else {
            listOf(Manifest.permission.ACCESS_FINE_LOCATION)
        }

    /** Android 13 and later ask before an app may show notifications. */
    fun notifications(sdk: Int = Build.VERSION.SDK_INT): List<String> =
        if (sdk >= Build.VERSION_CODES.TIRAMISU) listOf(Manifest.permission.POST_NOTIFICATIONS) else emptyList()

    /**
     * A set's state from Android's answers: every one granted; a rationale
     * offered (refused once, may ask again); asked in this run and still
     * refused with no rationale (Android won't show its prompt again); or
     * not asked yet.
     */
    fun state(granted: Boolean, rationale: Boolean, askedThisRun: Boolean): PermissionState = when {
        granted -> PermissionState.GRANTED
        rationale -> PermissionState.DENIED
        askedThisRun -> PermissionState.BLOCKED
        else -> PermissionState.NOT_ASKED
    }

    /** The radio as neon-core needs to know it. */
    fun radio(permissions: PermissionState, hasAdapter: Boolean, bluetoothOn: Boolean): Radio = when {
        !hasAdapter -> Radio.NO_ADAPTER
        permissions != PermissionState.GRANTED -> Radio.NO_PERMISSION
        !bluetoothOn -> Radio.BLUETOOTH_OFF
        else -> Radio.READY
    }
}
