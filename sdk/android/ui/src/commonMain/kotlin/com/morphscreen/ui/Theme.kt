// The default theme, from the design tokens (spec/tokens.json): light, dark and mono.

package com.morphscreen.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.Hyphens
import androidx.compose.ui.text.style.LineBreak

@Immutable
data class MorphColors(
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
    /** The strongest tint a heatmap cell gets, so its text stays readable. */
    val heatMax: Float = 0.65f,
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
        private fun of(p: Tokens.Palette) = MorphColors(
            page = Color(p.page), surface = Color(p.surface), tile = Color(p.tile),
            ink = Color(p.ink), ink2 = Color(p.ink2), ink3 = Color(p.ink3),
            line = Color(p.line), line2 = Color(p.line2),
            good = Color(p.good), goodBg = Color(p.goodBg), warn = Color(p.warn), warnBg = Color(p.warnBg),
            bad = Color(p.bad), badBg = Color(p.badBg), info = Color(p.info), infoBg = Color(p.infoBg),
            series = p.series.map { Color(it) },
            heatMax = p.heatMax,
        )

        // spec/tokens.json's palettes (Tokens.kt, generated).
        val Light = of(Tokens.light)
        val Dark = of(Tokens.dark)
        /** Grayscale: tones become ink on light grey (the web's data-theme="mono"). */
        val Mono = of(Tokens.mono)
    }
}

/** Type: the token scale (Tokens.kt), with how each kind of text breaks. */
internal object Type {
    // Running text hyphenates long words where the platform can (Android does).
    val body = Tokens.Styles.body.copy(hyphens = Hyphens.Auto)
    val callout = Tokens.Styles.callout.copy(hyphens = Hyphens.Auto)
    val footnote = Tokens.Styles.footnote.copy(hyphens = Hyphens.Auto)
    val caption = Tokens.Styles.caption
    // Titles share their lines evenly instead of stranding a word.
    val headline = Tokens.Styles.headline.copy(lineBreak = LineBreak.Heading)
    val title3 = Tokens.Styles.title3.copy(lineBreak = LineBreak.Heading)
    val title2 = Tokens.Styles.title2.copy(lineBreak = LineBreak.Heading)
    val title = Tokens.Styles.title.copy(lineBreak = LineBreak.Heading)
    val mono = Tokens.Styles.mono
}

internal val Radius = Tokens.radius

val LocalMorphColors = staticCompositionLocalOf { MorphColors.Light }

internal val colors: MorphColors
    @Composable get() = LocalMorphColors.current

/** The theme for the system's light or dark setting, or grayscale when `mono`. */
@Composable
fun morphColors(dark: Boolean = isSystemInDarkTheme(), mono: Boolean = false): MorphColors = if (mono) MorphColors.Mono else if (dark) MorphColors.Dark else MorphColors.Light
