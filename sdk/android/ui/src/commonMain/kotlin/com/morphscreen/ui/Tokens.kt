// Generated from spec/tokens.json by `node spec/tokens.ts`: edit that file, not this one.

package com.morphscreen.ui

import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

internal object Tokens {
    class Palette(
        val page: Long,
        val surface: Long,
        val tile: Long,
        val ink: Long,
        val ink2: Long,
        val ink3: Long,
        val line: Long,
        val line2: Long,
        val focus: Long,
        val good: Long,
        val goodBg: Long,
        val warn: Long,
        val warnBg: Long,
        val bad: Long,
        val badBg: Long,
        val info: Long,
        val infoBg: Long,
        val series: List<Long>,
        /** The strongest tint a heatmap cell gets, so its text stays readable. */
        val heatMax: Float,
    )

    val light = Palette(
        page = 0xFFFAFAF9,
        surface = 0xFFFFFFFF,
        tile = 0xFFF4F4F2,
        ink = 0xFF18191B,
        ink2 = 0xFF4A4E55,
        ink3 = 0xFF656A71,
        line = 0xFFE8E7E4,
        line2 = 0xFFD5D4D0,
        focus = 0xFF2F5BD3,
        good = 0xFF1D7A49,
        goodBg = 0xFFE7F3EB,
        warn = 0xFF8A5A00,
        warnBg = 0xFFFBF0D9,
        bad = 0xFFB3261E,
        badBg = 0xFFFBE8E6,
        info = 0xFF2F5BD3,
        infoBg = 0xFFEAF0FC,
        series = listOf(0xFF2F5BD3, 0xFF1E9E8F, 0xFFD08A1E, 0xFFB54A7A, 0xFF6B6FD4, 0xFF7B8794, 0xFF5F8F2E, 0xFFC25A35),
        heatMax = 0.65f,
    )
    val dark = Palette(
        page = 0xFF101113,
        surface = 0xFF16171A,
        tile = 0xFF1C1D21,
        ink = 0xFFECECEA,
        ink2 = 0xFFB2B5BA,
        ink3 = 0xFF8B8F95,
        line = 0xFF25272B,
        line2 = 0xFF33353A,
        focus = 0xFF7D9CFF,
        good = 0xFF5CC38A,
        goodBg = 0xFF15251C,
        warn = 0xFFE2B04A,
        warnBg = 0xFF292113,
        bad = 0xFFF07A70,
        badBg = 0xFF2C1716,
        info = 0xFF8AA6FF,
        infoBg = 0xFF172035,
        series = listOf(0xFF7D9CFF, 0xFF4FC7B8, 0xFFE6AC4F, 0xFFE07FAC, 0xFFA3A6F5, 0xFF9AA4AE, 0xFF9BCB68, 0xFFEC8B66),
        heatMax = 0.55f,
    )
    val mono = Palette(
        page = 0xFFFAFAF9,
        surface = 0xFFFFFFFF,
        tile = 0xFFF4F4F2,
        ink = 0xFF18191B,
        ink2 = 0xFF4A4E55,
        ink3 = 0xFF656A71,
        line = 0xFFE8E7E4,
        line2 = 0xFFD5D4D0,
        focus = 0xFF18191B,
        good = 0xFF18191B,
        goodBg = 0xFFECEBE8,
        warn = 0xFF18191B,
        warnBg = 0xFFECEBE8,
        bad = 0xFF18191B,
        badBg = 0xFFECEBE8,
        info = 0xFF4A4E55,
        infoBg = 0xFFF4F4F2,
        series = listOf(0xFF18191B, 0xFF6B6E73, 0xFFA3A6AA, 0xFFC9CBCE, 0xFF3F4246, 0xFF8A8D91, 0xFF55585C, 0xFFB4B6B9),
        heatMax = 0.5f,
    )

    // Spacing scale and corners.
    val s1 = 4.dp
    val s2 = 8.dp
    val s3 = 12.dp
    val s4 = 16.dp
    val s5 = 24.dp
    val s6 = 32.dp
    val radius = 6.dp
    val radiusSmall = 4.dp

    /** Type: size and line height in sp. */
    object Styles {
        val body = TextStyle(fontSize = 15.sp, lineHeight = 23.sp)
        val callout = TextStyle(fontSize = 14.sp, lineHeight = 20.sp)
        val footnote = TextStyle(fontSize = 13.sp, lineHeight = 18.sp)
        val caption = TextStyle(fontSize = 12.sp, lineHeight = 16.sp)
        val headline = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, fontWeight = FontWeight.SemiBold)
        val title3 = TextStyle(fontSize = 17.sp, lineHeight = 23.sp, fontWeight = FontWeight.SemiBold)
        val title2 = TextStyle(fontSize = 21.sp, lineHeight = 27.sp, fontWeight = FontWeight.SemiBold)
        val title = TextStyle(fontSize = 25.sp, lineHeight = 31.sp, fontWeight = FontWeight.SemiBold)
        val mono = TextStyle(fontSize = 13.sp, lineHeight = 20.sp, fontFamily = FontFamily.Monospace)
    }

    // Motion: durations in ms and the easing curve's control points.
    const val FAST = 120
    const val BASE = 180
    const val SLOW = 280
    val ease = floatArrayOf(0.2f, 0f, 0f, 1f)
}
