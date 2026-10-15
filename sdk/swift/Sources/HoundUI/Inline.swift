// Spans as SwiftUI Text: formatting, links, code, and components inside a
// sentence or a table cell (a Badge reads as a colored label).

import SwiftUI

func plainText(_ spans: [Span]) -> String {
    spans.map { s -> String in
        switch s {
        case let .text(t), let .code(t): return t
        case let .format(_, c), let .link(_, c), let .element(_, _, c): return plainText(c)
        case let .image(_, alt): return alt
        case .lineBreak: return "\n"
        }
    }.joined()
}

/// Text for spans. `base` is the font of the block they sit in.
func inlineText(_ spans: [Span], base: Font = .body) -> Text {
    spans.reduce(Text("")) { acc, s in acc + segment(s, base: base) }
}

private func segment(_ s: Span, base: Font) -> Text {
    switch s {
    case let .text(t):
        return Text(t)
    case let .code(t):
        return Text(t).font(.system(.callout, design: .monospaced)).foregroundColor(Theme.ink2)
    case .lineBreak:
        return Text("\n")
    case let .image(_, alt):
        return Text(alt.isEmpty ? "" : "[\(alt)]").foregroundColor(Theme.ink3)
    case let .link(href, c):
        var a = AttributedString(plainText(c))
        a.link = URL(string: href)
        a.underlineStyle = .single
        return Text(a)
    case let .format(f, c):
        let inner = inlineText(c, base: base)
        switch f {
        case "strong": return inner.fontWeight(.semibold)
        case "em": return inner.italic()
        case "s": return inner.strikethrough()
        case "u": return inner.underline()
        case "small", "sub", "sup": return inner.font(.footnote)
        case "kbd": return inner.font(.system(.callout, design: .monospaced))
        default: return inner
        }
    case let .element(type, attrs, c):
        let label = plainText(c)
        switch type {
        case "Badge":
            let tone = attrs["tone"]?.string
            let (fg, _) = Theme.tone(tone)
            let dot = tone == nil || tone == "neutral" ? "" : "● "
            return Text(dot + label).font(.caption.weight(.semibold)).foregroundColor(fg)
        case "Button":
            return Text(label).fontWeight(.semibold).foregroundColor(Theme.info)
        case "Avatar":
            return Text(attrs["name"]?.string ?? label).fontWeight(.semibold)
        default:
            return Text(label.isEmpty ? (attrs["label"]?.string ?? attrs["value"]?.string ?? "") : label)
        }
    }
}

/// Inline images in a block, shown under its text.
func inlineImages(_ spans: [Span]) -> [String] {
    spans.flatMap { s -> [String] in
        switch s {
        case let .image(src, _): return [src]
        case let .format(_, c), let .link(_, c), let .element(_, _, c): return inlineImages(c)
        default: return []
        }
    }
}

/// Asks with this text when tapped (a Button or follow-up inside text).
func askTarget(_ spans: [Span]) -> String? {
    for s in spans {
        if case let .element("Button", attrs, c) = s { return attrs["ask"]?.string ?? plainText(c) }
    }
    return nil
}
