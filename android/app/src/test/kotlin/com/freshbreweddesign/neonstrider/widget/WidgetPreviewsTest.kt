package com.freshbreweddesign.neonstrider.widget

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetPreviewsTest {
    @Test
    fun previewsGoUpAtMostEverySixHours() {
        val start = 1_000_000_000L
        assertTrue("never set", WidgetPreviews.due(null, start))
        assertFalse(WidgetPreviews.due(start, start + WidgetPreviews.EVERY_MS - 1))
        assertTrue(WidgetPreviews.due(start, start + WidgetPreviews.EVERY_MS))
        // A clock set back never holds them off for good.
        assertTrue(WidgetPreviews.due(start, start - 1))
    }
}
