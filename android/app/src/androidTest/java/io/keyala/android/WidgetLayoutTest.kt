package io.keyala.android

import android.appwidget.AppWidgetManager
import android.content.res.Configuration
import android.os.Bundle
import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import java.time.Instant
import java.util.Locale

class WidgetLayoutTest {
    @Test fun remoteViewsFitAndClearAllAccountData() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val now = Instant.now().toString()
        val sample = WidgetSnapshot(0, now, 12840000, 0, 0,
            listOf(4L, 2L, 8L, null, 6L, 0L, 12L, 3L, 7L, 9L, 4L, 10L, 7L, 14L),
            WidgetProvider("openai", 9120000), 2, 3720000, now, 3)
        instrumentation.runOnMainSync {
            for (locale in listOf("en", "ja", "zh-TW")) for (scale in listOf(1f, 2f)) {
                val base = instrumentation.targetContext
                val context = base.createConfigurationContext(Configuration(base.resources.configuration).apply {
                    fontScale = scale
                    setLocale(Locale.forLanguageTag(locale))
                })
                fun pixels(dp: Int) = (dp * context.resources.displayMetrics.density).toInt()
                for ((width, height) in listOf(114 to 100, 152 to 144, 180 to 110, 320 to 182)) {
                    val spending = width >= 180
                    val options = Bundle().apply {
                        putInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, width)
                        putInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, height)
                    }
                    val host = FrameLayout(context)
                    val root = widgetViews(context, sample, spending, options).apply(context, host)
                    val value = root.findViewById<TextView>(R.id.widget_value)
                    fun layout() {
                        root.measure(View.MeasureSpec.makeMeasureSpec(pixels(width), View.MeasureSpec.EXACTLY),
                            View.MeasureSpec.makeMeasureSpec(pixels(height), View.MeasureSpec.EXACTLY))
                        root.layout(0, 0, pixels(width), pixels(height))
                        assertTrue("$locale $width $scale", value.height >= value.lineHeight)
                    }
                    layout()
                    assertTrue(value.text.contains(if (spending) "12.84" else "3"))
                    widgetViews(context, null, spending, options).reapply(context, root)
                    layout()
                    assertEquals("—", value.text.toString())
                    if (spending) {
                        assertEquals(View.GONE, root.findViewById<View>(R.id.widget_trend).visibility)
                        assertEquals("", root.findViewById<TextView>(R.id.widget_breakdown).text.toString())
                    }
                }
            }
        }
    }
}
