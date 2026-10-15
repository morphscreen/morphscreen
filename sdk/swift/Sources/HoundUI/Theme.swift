// The default theme, from the design tokens (spec/tokens.json).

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

    /// One token, picked from the palette for the current scheme when drawn:
    /// mono when the app asks for it, else light or dark.
    static func token(_ pick: @escaping (Tokens.Palette) -> UInt32) -> Color {
        func pc(_ h: UInt32) -> PlatformColor {
            PlatformColor(red: CGFloat((h >> 16) & 0xFF) / 255, green: CGFloat((h >> 8) & 0xFF) / 255, blue: CGFloat(h & 0xFF) / 255, alpha: 1)
        }
        #if canImport(UIKit)
        return Color(UIColor { pc(pick(Theme.monochrome ? Tokens.mono : $0.userInterfaceStyle == .dark ? Tokens.dark : Tokens.light)) })
        #else
        return Color(NSColor(name: nil) { pc(pick(Theme.monochrome ? Tokens.mono : $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? Tokens.dark : Tokens.light)) })
        #endif
    }
}

/// The default theme: spec/tokens.json's palettes (Tokens.swift, generated),
/// light and dark with the system, or grayscale.
public enum Theme {
    /// The grayscale palette instead of light and dark (the web's data-theme="mono").
    /// Colors are resolved when drawn, so a change shows on the next redraw.
    public static var monochrome = false

    public static let page = Color.token { $0.page }
    public static let surface = Color.token { $0.surface }
    public static let tile = Color.token { $0.tile }
    public static let ink = Color.token { $0.ink }
    public static let ink2 = Color.token { $0.ink2 }
    public static let ink3 = Color.token { $0.ink3 }
    public static let line = Color.token { $0.line }
    public static let line2 = Color.token { $0.line2 }
    public static let focus = Color.token { $0.focus }
    public static let good = Color.token { $0.good }
    public static let goodBg = Color.token { $0.goodBg }
    public static let warn = Color.token { $0.warn }
    public static let warnBg = Color.token { $0.warnBg }
    public static let bad = Color.token { $0.bad }
    public static let badBg = Color.token { $0.badBg }
    public static let info = Color.token { $0.info }
    public static let infoBg = Color.token { $0.infoBg }
    /// Chart series, in order.
    public static let series: [Color] = Tokens.light.series.indices.map { i in Color.token { $0.series[i] } }
    public static let radius: CGFloat = Tokens.radius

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
