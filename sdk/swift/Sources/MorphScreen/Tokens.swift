// Generated from spec/tokens.json by `node spec/tokens.ts`: edit that file, not this one.

import SwiftUI

enum Tokens {
    struct Palette {
        let page: UInt32
        let surface: UInt32
        let tile: UInt32
        let ink: UInt32
        let ink2: UInt32
        let ink3: UInt32
        let line: UInt32
        let line2: UInt32
        let focus: UInt32
        let good: UInt32
        let goodBg: UInt32
        let warn: UInt32
        let warnBg: UInt32
        let bad: UInt32
        let badBg: UInt32
        let info: UInt32
        let infoBg: UInt32
        let series: [UInt32]
        /// The strongest tint a heatmap cell gets, so its text stays readable.
        let heatMax: Double
    }

    static let light = Palette(
        page: 0xFAFAF9,
        surface: 0xFFFFFF,
        tile: 0xF4F4F2,
        ink: 0x18191B,
        ink2: 0x4A4E55,
        ink3: 0x656A71,
        line: 0xE8E7E4,
        line2: 0xD5D4D0,
        focus: 0x2F5BD3,
        good: 0x1D7A49,
        goodBg: 0xE7F3EB,
        warn: 0x8A5A00,
        warnBg: 0xFBF0D9,
        bad: 0xB3261E,
        badBg: 0xFBE8E6,
        info: 0x2F5BD3,
        infoBg: 0xEAF0FC,
        series: [0x2F5BD3, 0x1E9E8F, 0xD08A1E, 0xB54A7A, 0x6B6FD4, 0x7B8794, 0x5F8F2E, 0xC25A35],
        heatMax: 0.65
    )
    static let dark = Palette(
        page: 0x101113,
        surface: 0x16171A,
        tile: 0x1C1D21,
        ink: 0xECECEA,
        ink2: 0xB2B5BA,
        ink3: 0x8B8F95,
        line: 0x25272B,
        line2: 0x33353A,
        focus: 0x7D9CFF,
        good: 0x5CC38A,
        goodBg: 0x15251C,
        warn: 0xE2B04A,
        warnBg: 0x292113,
        bad: 0xF07A70,
        badBg: 0x2C1716,
        info: 0x8AA6FF,
        infoBg: 0x172035,
        series: [0x7D9CFF, 0x4FC7B8, 0xE6AC4F, 0xE07FAC, 0xA3A6F5, 0x9AA4AE, 0x9BCB68, 0xEC8B66],
        heatMax: 0.55
    )
    static let mono = Palette(
        page: 0xFAFAF9,
        surface: 0xFFFFFF,
        tile: 0xF4F4F2,
        ink: 0x18191B,
        ink2: 0x4A4E55,
        ink3: 0x656A71,
        line: 0xE8E7E4,
        line2: 0xD5D4D0,
        focus: 0x18191B,
        good: 0x18191B,
        goodBg: 0xECEBE8,
        warn: 0x18191B,
        warnBg: 0xECEBE8,
        bad: 0x18191B,
        badBg: 0xECEBE8,
        info: 0x4A4E55,
        infoBg: 0xF4F4F2,
        series: [0x18191B, 0x6B6E73, 0xA3A6AA, 0xC9CBCE, 0x3F4246, 0x8A8D91, 0x55585C, 0xB4B6B9],
        heatMax: 0.5
    )

    // Spacing scale and corners, in points.
    static let s1: CGFloat = 4
    static let s2: CGFloat = 8
    static let s3: CGFloat = 12
    static let s4: CGFloat = 16
    static let s5: CGFloat = 24
    static let s6: CGFloat = 32
    static let radius: CGFloat = 6
    static let radiusSmall: CGFloat = 4

    /// Type: Dynamic Type styles, so text follows the reader's size setting.
    enum Fonts {
        static let body: Font = .body
        static let callout: Font = .callout
        static let footnote: Font = .footnote
        static let caption: Font = .caption
        static let headline: Font = .headline
        static let title3: Font = .title3.weight(.semibold)
        static let title2: Font = .title2.weight(.semibold)
        static let title: Font = .title.weight(.semibold)
        static let mono: Font = .system(.footnote, design: .monospaced)
    }

    // Motion, in seconds, and the easing curve's control points.
    static let fast = 0.12
    static let base = 0.18
    static let slow = 0.28
    static let ease = (0.2, 0.0, 0.0, 1.0)
}
