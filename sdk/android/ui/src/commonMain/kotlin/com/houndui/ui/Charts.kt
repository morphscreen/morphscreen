// Charts drawn on a Canvas: bar, stacked, horizontal, line, area, scatter,
// pie, donut and radar, with a legend and labelled axes.

package com.houndui.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.houndui.core.NodeData
import com.houndui.core.UINode
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

/** A chart cell as a number: "$3.5k" is 3500, anything else is missing. */
fun chartNumber(v: String): Double? {
    val t = v.filter { it !in "$€£₹¥,% " && !it.isWhitespace() }
    val digits = StringBuilder()
    var mult = 1.0
    for ((i, ch) in t.withIndex()) {
        if (ch.isDigit() || ch == '.' || ((ch == '-' || ch == '+') && i == 0)) {
            digits.append(ch)
        } else {
            mult = when (ch.lowercaseChar()) {
                'k' -> 1e3
                'm' -> 1e6
                'b' -> 1e9
                else -> 1.0
            }
            break
        }
    }
    return digits.toString().toDoubleOrNull()?.let { it * mult }
}

private class Series(val name: String, val values: List<Double?>)

/** Round steps for an axis from 0 (or the minimum, when negative) to the maximum. */
private fun ticks(lo: Double, hi: Double, count: Int = 4): List<Double> {
    if (hi <= lo) return listOf(lo)
    val raw = (hi - lo) / count
    val mag = 10.0.pow(floor(log10(raw)))
    val step = listOf(1.0, 2.0, 2.5, 5.0, 10.0).map { it * mag }.first { it >= raw }
    val start = floor(lo / step) * step
    return generateSequence(start) { it + step }.takeWhile { it <= hi + step * 0.5 }.toList()
}

private fun short(v: Double): String {
    val a = abs(v)
    return when {
        a >= 1e9 -> trim(v / 1e9) + "B"
        a >= 1e6 -> trim(v / 1e6) + "M"
        a >= 1e4 -> trim(v / 1e3) + "k"
        else -> trim(v)
    }
}

private fun trim(v: Double): String {
    val r = (v * 10).roundToInt() / 10.0
    return if (r == floor(r)) r.toLong().toString() else r.toString()
}

@Composable
internal fun ChartView(node: UINode) {
    val d = node.data as? NodeData.Table ?: return
    if (d.columns.size < 2) return
    val type = (node.attr("type") ?: "bar").lowercase()
    val labels = d.rows.map { it.firstOrNull() ?: "" }
    val series = d.columns.drop(1).mapIndexed { k, name -> Series(name, d.rows.map { r -> chartNumber(r.getOrNull(k + 1) ?: "") }) }
    val c = colors
    val tm = rememberTextMeasurer()
    val title = node.attr("title")
    val described = (title ?: "") + " " + type + " chart: " + labels.joinToString(", ")
    Column(Modifier.fillMaxWidth().semantics { contentDescription = described }, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (title != null || node.attr("y") != null) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
                Txt(title ?: "", Type.callout.copy(fontWeight = FontWeight.SemiBold), Modifier.weight(1f))
                if (type != "pie" && type != "donut") node.attr("y")?.let { Txt(it, Type.caption.copy(color = c.ink3)) }
            }
        }
        when (type) {
            "pie", "donut" -> Pie(labels, series[0].values, type == "donut")
            "radar" -> Canvas(Modifier.fillMaxWidth().height(240.dp)) { radar(labels, series, c, tm) }
            "horizontal" -> Canvas(Modifier.fillMaxWidth().height((labels.size.coerceAtLeast(1) * (18 + 10 * series.size) + 40).dp)) { horizontal(labels, series, c, tm) }
            else -> Canvas(Modifier.fillMaxWidth().height(200.dp)) { xy(type, labels, series, c, tm) }
        }
        if (series.size > 1 && type != "pie" && type != "donut") Legend(series.map { it.name })
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Legend(names: List<String>, values: List<String>? = null) {
    val c = colors
    FlowRow(horizontalArrangement = Arrangement.spacedBy(Tokens.s3), verticalArrangement = Arrangement.spacedBy(Tokens.s1)) {
        names.forEachIndexed { k, n ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.size(8.dp).background(c.series[k % c.series.size], RoundedCornerShape(2.dp)))
                Txt(n + (values?.getOrNull(k)?.let { "  $it" } ?: ""), Type.caption.copy(color = c.ink2))
            }
        }
    }
}

private val axisStyle = TextStyle(fontSize = 10.sp)

private fun DrawScope.label(tm: TextMeasurer, text: String, at: Offset, color: Color, alignEnd: Boolean = false, center: Boolean = false, maxWidth: Float = 140f) {
    val r = tm.measure(text, axisStyle.copy(color = color), maxLines = 1, overflow = TextOverflow.Ellipsis, constraints = Constraints(maxWidth = max(1, maxWidth.toInt())))
    val x = when {
        alignEnd -> at.x - r.size.width
        center -> at.x - r.size.width / 2f
        else -> at.x
    }
    drawText(r, topLeft = Offset(x, at.y - r.size.height / 2f))
}

private fun DrawScope.xy(type: String, labels: List<String>, series: List<Series>, c: HoundColors, tm: TextMeasurer) {
    val all = series.flatMap { it.values.filterNotNull() }
    if (all.isEmpty() || labels.isEmpty()) return
    val stacked = type == "stacked"
    val hi = if (stacked) labels.indices.maxOf { i -> series.sumOf { max(it.values[i] ?: 0.0, 0.0) } } else all.max()
    val lo = min(0.0, all.min())
    val ts = ticks(lo, max(hi, lo + 1))
    val top = ts.last()
    val bottom = ts.first()
    val left = 40.dp.toPx()
    val plotTop = 6.dp.toPx()
    val plotBottom = size.height - 20.dp.toPx()
    fun y(v: Double) = (plotBottom - (v - bottom) / (top - bottom) * (plotBottom - plotTop)).toFloat()
    for (t in ts) {
        drawLine(c.line, Offset(left, y(t)), Offset(size.width, y(t)), 1f)
        label(tm, short(t), Offset(left - 6.dp.toPx(), y(t)), c.ink3, alignEnd = true)
    }
    val n = labels.size
    val band = (size.width - left) / n
    // At most eight category labels, evenly spaced, so they never overlap.
    val every = ceil(n / min(8.0, max(1.0, ((size.width - left) / 70.dp.toPx()).toDouble()))).toInt().coerceAtLeast(1)
    for (i in labels.indices step every) label(tm, labels[i], Offset(left + band * (i + 0.5f), plotBottom + 11.dp.toPx()), c.ink3, center = true, maxWidth = band * every)
    when (type) {
        "line", "area", "scatter" -> series.forEachIndexed { k, s ->
            val color = c.series[k % c.series.size]
            val pts = s.values.mapIndexedNotNull { i, v -> v?.let { Offset(left + band * (i + 0.5f), y(it)) } }
            if (pts.isEmpty()) return@forEachIndexed
            if (type == "scatter") {
                for (p in pts) drawCircle(color, 3.5.dp.toPx(), p)
                return@forEachIndexed
            }
            val path = Path().apply { pts.forEachIndexed { i, p -> if (i == 0) moveTo(p.x, p.y) else lineTo(p.x, p.y) } }
            if (type == "area") {
                val fill = Path().apply {
                    addPath(path)
                    lineTo(pts.last().x, y(max(bottom, 0.0)))
                    lineTo(pts.first().x, y(max(bottom, 0.0)))
                    close()
                }
                drawPath(fill, color.copy(alpha = 0.15f))
            }
            drawPath(path, color, style = Stroke(2.dp.toPx()))
            if (pts.size <= 24) for (p in pts) drawCircle(color, 2.5.dp.toPx(), p)
        }
        else -> {
            val groupW = band * 0.72f
            for (i in labels.indices) {
                val x0 = left + band * i + (band - groupW) / 2
                if (stacked) {
                    var acc = 0.0
                    series.forEachIndexed { k, s ->
                        val v = max(s.values[i] ?: 0.0, 0.0)
                        drawRect(c.series[k % c.series.size], Offset(x0, y(acc + v)), Size(groupW, y(acc) - y(acc + v)))
                        acc += v
                    }
                } else {
                    val w = groupW / series.size
                    series.forEachIndexed { k, s ->
                        val v = s.values[i] ?: return@forEachIndexed
                        val y0 = y(max(v, 0.0))
                        val y1 = y(min(v, 0.0))
                        drawRect(c.series[k % c.series.size], Offset(x0 + w * k, y0), Size(max(w - 2f, 1f), max(y1 - y0, 1f)))
                    }
                }
            }
        }
    }
}

private fun DrawScope.horizontal(labels: List<String>, series: List<Series>, c: HoundColors, tm: TextMeasurer) {
    val all = series.flatMap { it.values.filterNotNull() }
    if (all.isEmpty()) return
    val ts = ticks(min(0.0, all.min()), max(all.max(), 1.0))
    val top = ts.last()
    val bottom = ts.first()
    val left = min(size.width * 0.35f, 150.dp.toPx())
    val plotRight = size.width - 8.dp.toPx()
    val plotBottom = size.height - 20.dp.toPx()
    fun x(v: Double) = (left + (v - bottom) / (top - bottom) * (plotRight - left)).toFloat()
    for (t in ts) {
        drawLine(c.line, Offset(x(t), 0f), Offset(x(t), plotBottom), 1f)
        label(tm, short(t), Offset(x(t), plotBottom + 11.dp.toPx()), c.ink3, center = true)
    }
    val band = plotBottom / labels.size
    val barH = band * 0.7f / series.size
    labels.forEachIndexed { i, l ->
        label(tm, l, Offset(0f, band * (i + 0.5f)), c.ink2, maxWidth = left - 8.dp.toPx())
        series.forEachIndexed { k, s ->
            val v = s.values[i] ?: return@forEachIndexed
            val y0 = band * i + band * 0.15f + barH * k
            drawRect(c.series[k % c.series.size], Offset(x(min(v, 0.0)), y0), Size(max(abs(x(v) - x(0.0)), 1f), barH - 1f))
        }
    }
}

private fun DrawScope.radar(labels: List<String>, series: List<Series>, c: HoundColors, tm: TextMeasurer) {
    val n = labels.size.coerceAtLeast(1)
    val maxV = max(series.flatMap { it.values.filterNotNull() }.maxOrNull() ?: 1.0, 1.0)
    val center = Offset(size.width / 2, size.height / 2)
    val r = min(size.width, size.height) / 2 - 28.dp.toPx()
    fun pt(k: Int, v: Double): Offset {
        val a = -PI / 2 + 2 * PI * k / n
        return Offset((center.x + r * v / maxV * cos(a)).toFloat(), (center.y + r * v / maxV * sin(a)).toFloat())
    }
    for (f in listOf(1.0 / 3, 2.0 / 3, 1.0)) {
        val p = Path().apply { for (k in 0 until n) pt(k, maxV * f).let { if (k == 0) moveTo(it.x, it.y) else lineTo(it.x, it.y) }; close() }
        drawPath(p, c.line, style = Stroke(1f))
    }
    labels.forEachIndexed { k, l -> label(tm, l, pt(k, maxV * 1.18), c.ink3, center = true) }
    series.forEachIndexed { j, s ->
        val p = Path().apply { for (k in labels.indices) pt(k, s.values[k] ?: 0.0).let { if (k == 0) moveTo(it.x, it.y) else lineTo(it.x, it.y) }; close() }
        val color = c.series[j % c.series.size]
        drawPath(p, color.copy(alpha = 0.16f))
        drawPath(p, color, style = Stroke(1.5.dp.toPx()))
    }
}

@Composable
private fun Pie(labels: List<String>, values: List<Double?>, donut: Boolean) {
    val c = colors
    val vs = values.map { max(it ?: 0.0, 0.0) }
    val total = vs.sum()
    val pct = vs.map { if (total > 0) "${(it / total * 100).roundToInt()}%" else "" }
    // Legend beside the pie when there's room, under it in a narrow column.
    androidx.compose.ui.layout.Layout(content = {
        Canvas(Modifier.size(180.dp)) {
            var start = -90f
            vs.forEachIndexed { k, v ->
                if (total <= 0) return@forEachIndexed
                val sweep = (v / total * 360).toFloat()
                val color = c.series[k % c.series.size]
                if (donut) {
                    val w = size.minDimension * 0.2f
                    drawArc(color, start, max(sweep - 1f, 0.5f), false, Offset(w / 2, w / 2), Size(size.width - w, size.height - w), style = Stroke(w))
                } else {
                    drawArc(color, start, max(sweep - 0.6f, 0.5f), true)
                }
                start += sweep
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            labels.forEachIndexed { k, l ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(Modifier.size(8.dp).background(c.series[k % c.series.size], RoundedCornerShape(2.dp)))
                    Txt(l, Type.footnote.copy(color = c.ink2), Modifier.weight(1f), maxLines = 1)
                    Txt(pct[k], Type.footnote.copy(fontFeatureSettings = "tnum"))
                }
            }
        }
    }) { ms, cons ->
        val width = if (cons.hasBoundedWidth) cons.maxWidth else 480.dp.roundToPx()
        val pie = ms[0].measure(Constraints())
        val gap = 24.dp.roundToPx()
        val beside = width >= pie.width + gap + 160.dp.roundToPx()
        val legendW = if (beside) width - pie.width - gap else width
        val legend = ms[1].measure(Constraints(minWidth = legendW, maxWidth = legendW))
        val h = if (beside) max(pie.height, legend.height) else pie.height + 14.dp.roundToPx() + legend.height
        layout(width, h) {
            if (beside) {
                pie.place(0, (h - pie.height) / 2)
                legend.place(pie.width + gap, (h - legend.height) / 2)
            } else {
                pie.place(0, 0)
                legend.place(0, pie.height + 14.dp.roundToPx())
            }
        }
    }
}
