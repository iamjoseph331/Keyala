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
    val snapshot = WidgetCache.read(context)
    val asOf = snapshot?.let { if (spending) it.spendingAsOf else it.inboxAsOf }
    val stale = asOf?.let { runCatching { widgetStale(it) }.getOrDefault(true) } ?: false
    val normal = context.getColor(R.color.widget_primary)
    val muted = context.getColor(R.color.widget_secondary)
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
            DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT, locale).apply {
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
    views.setTextViewText(R.id.widget_notice, notices.joinToString("\n"))
    views.setTextColor(R.id.widget_value, if (stale) muted else normal)
    val unknown = context.getString(R.string.wallet_unknown_cost)
    if (spending) {
        views.setTextViewText(R.id.widget_value, snapshot?.totalMicro?.let(::widgetMoney) ?: unknown)
        val options = manager.getAppWidgetOptions(id)
        val height = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 150)
        val roomy = height / context.resources.configuration.fontScale >= 130
        val wide = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 230) >= 210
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
        val showTrend = roomy && trend.any { it != null }
        views.setViewVisibility(R.id.widget_trend, if (showTrend) View.VISIBLE else View.GONE)
        if (showTrend) {
            views.setImageViewBitmap(R.id.widget_trend, trendBitmap(trend, if (stale) muted else normal))
            val description = trend.joinToString(", ") { it?.let(::widgetMoney) ?: unknown }
            views.setContentDescription(R.id.widget_trend, context.getString(R.string.widget_trend_description, description))
        }
    } else {
        val count = snapshot?.pendingCount?.let { NumberFormat.getIntegerInstance(locale).format(it) } ?: unknown
        views.setTextViewText(R.id.widget_value, count)
    }
    manager.updateAppWidget(id, views)
}

private fun widgetMoney(micro: Long): String = "USD " + money(JsonPrimitive(micro.toBigDecimal().movePointLeft(6))).removePrefix("$")

private fun trendBitmap(values: List<Long?>, color: Int): Bitmap {
    val bitmap = Bitmap.createBitmap(260, 32, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color; strokeWidth = 2f; strokeCap = Paint.Cap.ROUND }
    val maximum = values.filterNotNull().maxOrNull()?.coerceAtLeast(1) ?: 1
    var previous: Pair<Float, Float>? = null
    values.forEachIndexed { index, value ->
        if (value == null) previous = null else {
            val x = 3f + index * (254f / (values.size - 1))
            val y = 29f - (value.toDouble() / maximum * 26).toFloat()
            previous?.let { (oldX, oldY) -> canvas.drawLine(oldX, oldY, x, y, paint) }
            canvas.drawCircle(x, y, 2f, paint)
            previous = x to y
        }
    }
    return bitmap
}
