// The default theme, the same tokens as render/theme.css, light and dark.

import SwiftUI
#if canImport(UIKit)
import UIKit
typealias PlatformColor = UIColor
#else
import AppKit
typealias PlatformColor = NSColor
#endif

extension Color {
    init(hex: UInt32) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255, blue: Double(hex & 0xFF) / 255)
    }

    /// One color per scheme.
    static func scheme(_ light: UInt32, _ dark: UInt32) -> Color {
        func pc(_ h: UInt32) -> PlatformColor {
            PlatformColor(red: CGFloat((h >> 16) & 0xFF) / 255, green: CGFloat((h >> 8) & 0xFF) / 255, blue: CGFloat(h & 0xFF) / 255, alpha: 1)
        }
        #if canImport(UIKit)
        return Color(UIColor { $0.userInterfaceStyle == .dark ? pc(dark) : pc(light) })
        #else
        return Color(NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? pc(dark) : pc(light) })
        #endif
    }
}

public enum Theme {
    public static let page = Color.scheme(0xFAFAF9, 0x101113)
    public static let surface = Color.scheme(0xFFFFFF, 0x16171A)
    public static let tile = Color.scheme(0xF4F4F2, 0x1C1D21)
    public static let ink = Color.scheme(0x18191B, 0xECECEA)
    public static let ink2 = Color.scheme(0x4A4E55, 0xB2B5BA)
    public static let ink3 = Color.scheme(0x656A71, 0x8B8F95)
    public static let line = Color.scheme(0xE8E7E4, 0x25272B)
    public static let line2 = Color.scheme(0xD5D4D0, 0x33353A)
    public static let good = Color.scheme(0x1D7A49, 0x5CC38A)
    public static let goodBg = Color.scheme(0xE7F3EB, 0x15251C)
    public static let warn = Color.scheme(0x8A5A00, 0xE2B04A)
    public static let warnBg = Color.scheme(0xFBF0D9, 0x292113)
    public static let bad = Color.scheme(0xB3261E, 0xF07A70)
    public static let badBg = Color.scheme(0xFBE8E6, 0x2C1716)
    public static let info = Color.scheme(0x2F5BD3, 0x8AA6FF)
    public static let infoBg = Color.scheme(0xEAF0FC, 0x172035)
    /// Chart series, in order.
    public static let series: [Color] = [
        .scheme(0x2F5BD3, 0x7D9CFF), .scheme(0x1E9E8F, 0x4FC7B8), .scheme(0xD08A1E, 0xE6AC4F), .scheme(0xB54A7A, 0xE07FAC),
        .scheme(0x6B6FD4, 0xA3A6F5), .scheme(0x7B8794, 0x9AA4AE), .scheme(0x5F8F2E, 0x9BCB68), .scheme(0xC25A35, 0xEC8B66),
    ]
    public static let radius: CGFloat = 6

    /// (foreground, background) for a tone.
    public static func tone(_ t: String?) -> (Color, Color) {
        switch t {
        case "success": return (good, goodBg)
        case "warning": return (warn, warnBg)
        case "danger": return (bad, badBg)
        case "info": return (info, infoBg)
        default: return (ink2, tile)
        }
    }
}
