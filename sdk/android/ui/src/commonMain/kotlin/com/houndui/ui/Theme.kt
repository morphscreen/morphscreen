// The default theme: the same tokens as render/theme.css, light and dark.

package com.houndui.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.Hyphens
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Immutable
data class HoundColors(
    val page: Color,
    val surface: Color,
    val tile: Color,
    val ink: Color,
    val ink2: Color,
    val ink3: Color,
    val line: Color,
    val line2: Color,
    val good: Color,
    val goodBg: Color,
    val warn: Color,
    val warnBg: Color,
    val bad: Color,
    val badBg: Color,
    val info: Color,
    val infoBg: Color,
    /** Chart series, in order. */
    val series: List<Color>,
) {
    /** (foreground, background) for a tone. */
    fun tone(t: String?): Pair<Color, Color> = when (t) {
        "success" -> good to goodBg
        "warning" -> warn to warnBg
        "danger" -> bad to badBg
        "info" -> info to infoBg
        else -> ink2 to tile
    }

    companion object {
        val Light = HoundColors(
            page = Color(0xFFFAFAF9), surface = Color(0xFFFFFFFF), tile = Color(0xFFF4F4F2),
            ink = Color(0xFF18191B), ink2 = Color(0xFF4A4E55), ink3 = Color(0xFF656A71),
            line = Color(0xFFE8E7E4), line2 = Color(0xFFD5D4D0),
            good = Color(0xFF1D7A49), goodBg = Color(0xFFE7F3EB), warn = Color(0xFF8A5A00), warnBg = Color(0xFFFBF0D9),
            bad = Color(0xFFB3261E), badBg = Color(0xFFFBE8E6), info = Color(0xFF2F5BD3), infoBg = Color(0xFFEAF0FC),
            series = listOf(0xFF2F5BD3, 0xFF1E9E8F, 0xFFD08A1E, 0xFFB54A7A, 0xFF6B6FD4, 0xFF7B8794, 0xFF5F8F2E, 0xFFC25A35).map { Color(it) },
        )
        val Dark = HoundColors(
            page = Color(0xFF101113), surface = Color(0xFF16171A), tile = Color(0xFF1C1D21),
            ink = Color(0xFFECECEA), ink2 = Color(0xFFB2B5BA), ink3 = Color(0xFF8B8F95),
            line = Color(0xFF25272B), line2 = Color(0xFF33353A),
            good = Color(0xFF5CC38A), goodBg = Color(0xFF15251C), warn = Color(0xFFE2B04A), warnBg = Color(0xFF292113),
            bad = Color(0xFFF07A70), badBg = Color(0xFF2C1716), info = Color(0xFF8AA6FF), infoBg = Color(0xFF172035),
            series = listOf(0xFF7D9CFF, 0xFF4FC7B8, 0xFFE6AC4F, 0xFFE07FAC, 0xFFA3A6F5, 0xFF9AA4AE, 0xFF9BCB68, 0xFFEC8B66).map { Color(it) },
        )
    }
}

/** Type sizes, one place to change them. */
internal object Type {
    // Running text hyphenates long words where the platform can (Android does).
    val body = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, hyphens = Hyphens.Auto)
    val callout = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, hyphens = Hyphens.Auto)
    val footnote = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, hyphens = Hyphens.Auto)
    val caption = TextStyle(fontSize = 12.sp, lineHeight = 16.sp)
    val caption2 = TextStyle(fontSize = 11.sp, lineHeight = 14.sp)
    // Titles share their lines evenly instead of stranding a word.
    val headline = TextStyle(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, lineBreak = LineBreak.Heading)
    val title3 = TextStyle(fontSize = 19.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold, lineBreak = LineBreak.Heading)
    val title2 = TextStyle(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold, lineBreak = LineBreak.Heading)
    val title = TextStyle(fontSize = 26.sp, lineHeight = 32.sp, fontWeight = FontWeight.SemiBold, lineBreak = LineBreak.Heading)
    val mono = TextStyle(fontSize = 13.sp, lineHeight = 19.sp, fontFamily = FontFamily.Monospace)
}

internal val Radius = 6.dp

val LocalHoundColors = staticCompositionLocalOf { HoundColors.Light }

internal val colors: HoundColors
    @Composable get() = LocalHoundColors.current

/** The theme for the system's light or dark setting. */
@Composable
fun houndColors(dark: Boolean = isSystemInDarkTheme()): HoundColors = if (dark) HoundColors.Dark else HoundColors.Light
