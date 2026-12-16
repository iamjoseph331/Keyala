package io.keyala.android

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.JsonPrimitive
import java.text.DateFormat
import java.text.NumberFormat
import java.time.Instant
import java.util.Date
import java.util.TimeZone

internal const val widgetTabExtra = "io.keyala.android.WIDGET_TAB"

internal object WidgetCache {
    private fun preferences(context: Context) = context.getSharedPreferences("home_widgets", Context.MODE_PRIVATE)
    fun read(context: Context): WidgetSnapshot? = preferences(context).getString("snapshot", null)?.let {
        runCatching { wireJson.decodeFromString<WidgetSnapshot>(it) }.getOrNull()
    }

    fun write(context: Context, snapshot: WidgetSnapshot) {
        if (preferences(context).edit().putString("snapshot", wireJson.encodeToString(snapshot)).commit()) redraw(context)
    }

    fun clear(context: Context) {
        preferences(context).edit().clear().commit()
        redraw(context)
    }

    fun installed(context: Context) = widgets(context).any { (_, ids) -> ids.isNotEmpty() }

    private fun widgets(context: Context): List<Pair<Boolean, IntArray>> {
        val manager = AppWidgetManager.getInstance(context)
        return listOf(
            true to manager.getAppWidgetIds(ComponentName(context, SpendingWidget::class.java)),
            false to manager.getAppWidgetIds(ComponentName(context, InboxWidget::class.java)),
        )
    }

    private fun redraw(context: Context) {
        val manager = AppWidgetManager.getInstance(context)
        widgets(context).forEach { (spending, ids) -> ids.forEach { id -> renderWidget(context, manager, id, spending) } }
    }
}

class SpendingWidget : KeyalaWidget(true)
class InboxWidget : KeyalaWidget(false)

open class KeyalaWidget(private val spending: Boolean) : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        ids.forEach { renderWidget(context, manager, it, spending) }
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) {
        renderWidget(context, manager, id, spending)
    }
}

private fun renderWidget(context: Context, manager: AppWidgetManager, id: Int, spending: Boolean) {
    manager.updateAppWidget(id, widgetViews(context, WidgetCache.read(context), spending, manager.getAppWidgetOptions(id)))
}

internal fun widgetViews(context: Context, snapshot: WidgetSnapshot?, spending: Boolean, options: Bundle): RemoteViews {
    val width = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, if (spending) 240 else 120)
    val height = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, if (spending) 150 else 100)
    val scale = context.resources.configuration.fontScale
    val compact = height / scale < 112 || width / scale < 140
    val asOf = snapshot?.let { if (spending) it.spendingAsOf else it.inboxAsOf }
    val stale = asOf?.let { runCatching { widgetStale(it) }.getOrDefault(true) } ?: false
    val normal = context.getColor(if (spending) R.color.widget_primary else R.color.widget_inbox_ink)
    val muted = context.getColor(if (spending) R.color.widget_secondary else R.color.widget_inbox_detail)
    val views = RemoteViews(context.packageName, if (spending) R.layout.widget_spending else R.layout.widget_inbox)
    val title = if (spending) R.string.widget_spending_title else R.string.widget_inbox_title
    views.setTextViewText(R.id.widget_title, context.getString(title))
    val intent = Intent(context, MainActivity::class.java).apply {
        putExtra(widgetTabExtra, if (spending) "wallet" else "inbox")
        addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    }
    views.setOnClickPendingIntent(R.id.widget_root, PendingIntent.getActivity(
        context, if (spending) 1 else 2, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    ))
    val locale = context.resources.configuration.locales[0]
    val timestamp = asOf?.let {
        runCatching {
            val format = if (compact && !stale) DateFormat.getTimeInstance(DateFormat.SHORT, locale)
                else DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT, locale)
            format.apply {
                timeZone = TimeZone.getTimeZone("UTC")
            }.format(Date.from(Instant.parse(it)))
        }.getOrNull()
    }
    views.setTextViewText(R.id.widget_source,
        timestamp?.let { context.getString(R.string.widget_source_time, it) } ?: context.getString(R.string.widget_source))
    val notices = buildList {
        if (snapshot == null) add(context.getString(R.string.widget_open_app))
        if (stale) add(context.getString(R.string.widget_stale))
        if (spending && snapshot != null && (snapshot.unmetered > 0 || snapshot.uncertain > 0)) {
            add(context.getString(R.string.widget_incomplete, snapshot.unmetered, snapshot.uncertain))
        }
    }
    val notice = notices.joinToString("\n")
    views.setTextViewText(R.id.widget_notice, notice)
    views.setViewVisibility(R.id.widget_notice, if (notices.isEmpty()) View.GONE else View.VISIBLE)
    views.setViewVisibility(R.id.widget_source, if (notices.isNotEmpty() && compact) View.GONE else View.VISIBLE)
    if (compact) {
        val padding = (8 * context.resources.displayMetrics.density).toInt()
        views.setViewPadding(R.id.widget_root, padding, padding, padding, padding)
        for (label in listOf(R.id.widget_title, R.id.widget_source, R.id.widget_notice)) {
            views.setTextViewTextSize(label, android.util.TypedValue.COMPLEX_UNIT_DIP, if (label == R.id.widget_title) 12f else 10f)
        }
    }
    views.setTextColor(R.id.widget_value, if (stale) muted else normal)
    val unknown = "—"
    if (spending) {
        views.setTextViewText(R.id.widget_value, snapshot?.totalMicro?.let(::widgetMoney) ?: unknown)
        val wide = width / scale >= 230
        val roomy = height / scale >= 150 + 16 * notices.size
        val leading = snapshot?.leading
        val breakdown = leading?.let {
            val provider = when (it.vendor) {
                "openai" -> "OpenAI"
                "anthropic" -> "Anthropic"
                "openrouter" -> "OpenRouter"
                else -> context.getString(R.string.widget_other_provider)
            }
            val top = "$provider ${widgetMoney(it.costMicro)}"
            snapshot.otherMicro?.let { rest ->
                top + "\n" + context.getString(R.string.widget_other_total, snapshot.otherCount, widgetMoney(rest))
            } ?: top
        }.orEmpty()
        views.setTextViewText(R.id.widget_breakdown, breakdown)
        views.setTextColor(R.id.widget_breakdown, if (stale) muted else normal)
        views.setViewVisibility(R.id.widget_breakdown, if (roomy && wide && breakdown.isNotEmpty()) View.VISIBLE else View.GONE)
        val trend = snapshot?.trendMicro.orEmpty()
        val showTrend = wide && !compact && trend.size == 14 && trend.any { it != null }
        views.setViewVisibility(R.id.widget_mascot, if (wide && !showTrend) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.widget_trend, if (showTrend) View.VISIBLE else View.GONE)
        if (showTrend) {
            views.setImageViewBitmap(R.id.widget_trend, trendBitmap(trend, if (stale) muted else context.getColor(R.color.widget_accent)))
            val description = trend.joinToString(", ") { it?.let(::widgetMoney) ?: unknown }
            views.setContentDescription(R.id.widget_trend, context.getString(R.string.widget_trend_description, description))
        }
    } else {
        val count = snapshot?.pendingCount?.let { NumberFormat.getIntegerInstance(locale).format(it) } ?: unknown
        views.setTextViewText(R.id.widget_value, count)
        views.setViewVisibility(R.id.widget_mascot, if (width >= 124 && count.length <= 3) View.VISIBLE else View.GONE)
    }
    return views
}

private fun widgetMoney(micro: Long): String = "USD " + money(JsonPrimitive(micro.toBigDecimal().movePointLeft(6))).removePrefix("$")

private fun trendBitmap(values: List<Long?>, color: Int): Bitmap {
    val bitmap = Bitmap.createBitmap(280, 100, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color }
    val peak = values.filterNotNull().maxOrNull()?.coerceAtLeast(1) ?: 1
    values.forEachIndexed { index, amount ->
        // Leave missing days empty. A measured zero has a baseline mark.
        if (amount != null) {
            val x = index * 20f + 3f
            val h = (amount.toDouble() / peak * 92).toFloat().coerceAtLeast(4f)
            paint.alpha = if (index == values.lastIndex) 255 else 170
            canvas.drawRoundRect(x, 96f - h, x + 13f, 96f, 6f, 6f, paint)
        }
    }
    return bitmap
}
