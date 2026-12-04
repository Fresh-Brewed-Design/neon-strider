package com.freshbreweddesign.neonstrider.deck

import android.Manifest
import org.junit.Assert.assertEquals
import org.junit.Test

class LinkPermissionsTest {
    @Test
    fun nearbyDevicesFromAndroid12AndLocationBefore() {
        assertEquals(
            listOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT),
            LinkPermissions.radio(31),
        )
        assertEquals(listOf(Manifest.permission.ACCESS_FINE_LOCATION), LinkPermissions.radio(30))
        assertEquals(listOf(Manifest.permission.ACCESS_FINE_LOCATION), LinkPermissions.radio(28))
    }

    @Test
    fun notificationsAreAskedFromAndroid13() {
        assertEquals(listOf(Manifest.permission.POST_NOTIFICATIONS), LinkPermissions.notifications(33))
        assertEquals(emptyList<String>(), LinkPermissions.notifications(32))
    }

    @Test
    fun answersMapToAState() {
        assertEquals(PermissionState.GRANTED, LinkPermissions.state(granted = true, rationale = false, askedThisRun = true))
        assertEquals(PermissionState.NOT_ASKED, LinkPermissions.state(granted = false, rationale = false, askedThisRun = false))
        assertEquals(PermissionState.DENIED, LinkPermissions.state(granted = false, rationale = true, askedThisRun = true))
        assertEquals(PermissionState.DENIED, LinkPermissions.state(granted = false, rationale = true, askedThisRun = false))
        assertEquals(PermissionState.BLOCKED, LinkPermissions.state(granted = false, rationale = false, askedThisRun = true))
    }

    @Test
    fun theRadioNeedsAnAdapterThenPermissionThenBluetoothOn() {
        val granted = PermissionState.GRANTED
        assertEquals(Radio.NO_ADAPTER, LinkPermissions.radio(granted, hasAdapter = false, bluetoothOn = false))
        assertEquals(Radio.NO_PERMISSION, LinkPermissions.radio(PermissionState.BLOCKED, hasAdapter = true, bluetoothOn = true))
        assertEquals(Radio.BLUETOOTH_OFF, LinkPermissions.radio(granted, hasAdapter = true, bluetoothOn = false))
        assertEquals(Radio.READY, LinkPermissions.radio(granted, hasAdapter = true, bluetoothOn = true))
    }
}
