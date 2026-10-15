// Charts on Swift Charts: bar, stacked, horizontal, line, area, scatter, pie
// and donut; radar drawn as a shape (Swift Charts has none).

import Charts
import SwiftUI

/// A chart cell as a number: "$3.5k" is 3500, anything else is missing.
func chartNumber(_ v: String) -> Double? {
    let t = v.filter { !"$€£₹¥,% ".contains($0) && !$0.isWhitespace }
    var digits = ""
    var mult = 1.0
    for (i, c) in t.enumerated() {
        if c.isNumber || c == "." || ((c == "-" || c == "+") && i == 0) {
            digits.append(c)
        } else {
            switch c.lowercased() {
            case "k": mult = 1e3
            case "m": mult = 1e6
            case "b": mult = 1e9
            default: break
            }
            break
        }
    }
    return Double(digits).map { $0 * mult }
}

struct ChartPoint: Identifiable {
    let id: Int
    let label: String
    let series: String
    let value: Double
    let order: Int
}

struct ChartView: View {
    let node: UINode

    var body: some View {
        if case let .table(columns, rows) = node.data, columns.count >= 2 {
            let type = (node.attr("type") ?? "bar").lowercased()
            let points = rows.enumerated().flatMap { r, row in
                columns.dropFirst().enumerated().compactMap { k, name -> ChartPoint? in
                    guard let v = chartNumber(k + 1 < row.count ? row[k + 1] : "") else { return nil }
                    return ChartPoint(id: r * 64 + k, label: row.first ?? "", series: name, value: v, order: r)
                }
            }
            let seriesNames = Array(columns.dropFirst())
            VStack(alignment: .leading, spacing: 10) {
                if node.attr("title") != nil || node.attr("y") != nil {
                    HStack(alignment: .firstTextBaseline) {
                        Text(node.attr("title") ?? "").font(.subheadline.weight(.semibold))
                        Spacer()
                        if type != "pie" && type != "donut", let y = node.attr("y") { Text(y).font(.caption).foregroundColor(Theme.ink3) }
                    }
                }
                switch type {
                case "pie", "donut":
                    Pie(points: points.filter { $0.series == seriesNames[0] }, donut: type == "donut")
                case "radar":
                    Radar(points: points, series: seriesNames).frame(height: 240)
                default:
                    // Horizontal bars get room for every series in every row.
                    XYChart(points: points, series: seriesNames, type: type)
                        .frame(height: type == "horizontal" ? CGFloat(max(rows.count, 1)) * CGFloat(18 + 10 * seriesNames.count) + 40 : 200)
                }
            }
        }
    }
}

private struct XYChart: View {
    let points: [ChartPoint]
    let series: [String]
    let type: String

    var body: some View {
        Chart(points) { p in
            switch type {
            case "line":
                LineMark(x: .value("x", p.label), y: .value("y", p.value), series: .value("s", p.series))
                    .interpolationMethod(.monotone)
                    .foregroundStyle(by: .value("s", p.series))
            case "area":
                AreaMark(x: .value("x", p.label), y: .value("y", p.value), stacking: .unstacked)
                    .interpolationMethod(.monotone)
                    .foregroundStyle(by: .value("s", p.series))
                    .opacity(0.15)
                LineMark(x: .value("x", p.label), y: .value("y", p.value), series: .value("s", p.series))
                    .interpolationMethod(.monotone)
                    .foregroundStyle(by: .value("s", p.series))
            case "scatter":
                PointMark(x: .value("x", p.label), y: .value("y", p.value)).foregroundStyle(by: .value("s", p.series))
            case "horizontal":
                BarMark(x: .value("y", p.value), y: .value("x", p.label))
                    .foregroundStyle(by: .value("s", p.series))
                    .position(by: .value("s", p.series))
            case "stacked":
                BarMark(x: .value("x", p.label), y: .value("y", p.value)).foregroundStyle(by: .value("s", p.series))
            default:
                BarMark(x: .value("x", p.label), y: .value("y", p.value))
                    .foregroundStyle(by: .value("s", p.series))
                    .position(by: .value("s", p.series))
            }
        }
        .chartForegroundStyleScale(domain: series, range: series.indices.map { Theme.series[$0 % Theme.series.count] })
        .chartLegend(series.count > 1 ? .visible : .hidden)
        .chartXAxis {
            if type == "horizontal" {
                AxisMarks { AxisValueLabel().font(.caption2) }
            } else {
                // Labels that would overlap are dropped, not drawn on top of each other.
                AxisMarks(values: xLabels) { AxisValueLabel(collisionResolution: .greedy(minimumSpacing: 6)).font(.caption2) }
            }
        }
    }

    /// At most eight category labels on the x axis, evenly spaced, last one kept.
    private var xLabels: [String] {
        var seen = Set<String>(), all: [String] = []
        for p in points.sorted(by: { $0.order < $1.order }) where seen.insert(p.label).inserted { all.append(p.label) }
        guard all.count > 8 else { return all }
        let step = Int((Double(all.count) / 8).rounded(.up))
        return all.indices.filter { $0 % step == 0 }.map { all[$0] }
    }
}

private struct Pie: View {
    let points: [ChartPoint]
    let donut: Bool

    var body: some View {
        PieLayout { pie; legend }
    }

    private var pie: some View {
        Chart(points) { p in
            SectorMark(angle: .value("v", max(p.value, 0)), innerRadius: .ratio(donut ? 0.6 : 0), angularInset: 1)
                .foregroundStyle(Theme.series[p.order % Theme.series.count])
        }
        .frame(width: 180, height: 180)
    }

    private var legend: some View {
        let total = points.reduce(0) { $0 + max($1.value, 0) }
        return VStack(alignment: .leading, spacing: 6) {
            ForEach(points) { p in
                HStack(spacing: 6) {
                    RoundedRectangle(cornerRadius: 2).fill(Theme.series[p.order % Theme.series.count]).frame(width: 8, height: 8)
                    Text(p.label).font(.footnote).foregroundColor(Theme.ink2).lineLimit(1)
                    Spacer(minLength: 8)
                    Text(total > 0 ? "\(Int((p.value / total * 100).rounded()))%" : "").font(.footnote).monospacedDigit()
                }
            }
        }
    }
}

/// The legend beside the pie when there's room for it, under it in a narrow
/// column. One measuring pass, unlike ViewThatFits, which lays out both.
private struct PieLayout: Layout {
    let gap: CGFloat = 24, legendMin: CGFloat = 160

    private func beside(_ width: CGFloat, _ pie: CGSize) -> Bool { width >= pie.width + gap + legendMin }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? 480
        let pie = subviews[0].sizeThatFits(.unspecified)
        if beside(width, pie) {
            let legend = subviews[1].sizeThatFits(ProposedViewSize(width: width - pie.width - gap, height: nil))
            return CGSize(width: width, height: max(pie.height, legend.height))
        }
        let legend = subviews[1].sizeThatFits(ProposedViewSize(width: width, height: nil))
        return CGSize(width: width, height: pie.height + 14 + legend.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let pie = subviews[0].sizeThatFits(.unspecified)
        if beside(bounds.width, pie) {
            let w = bounds.width - pie.width - gap
            let legend = subviews[1].sizeThatFits(ProposedViewSize(width: w, height: nil))
            subviews[0].place(at: CGPoint(x: bounds.minX, y: bounds.midY - pie.height / 2), proposal: .unspecified)
            subviews[1].place(at: CGPoint(x: bounds.minX + pie.width + gap, y: bounds.midY - legend.height / 2), proposal: ProposedViewSize(width: w, height: nil))
        } else {
            subviews[0].place(at: bounds.origin, proposal: .unspecified)
            subviews[1].place(at: CGPoint(x: bounds.minX, y: bounds.minY + pie.height + 14), proposal: ProposedViewSize(width: bounds.width, height: nil))
        }
    }
}

private struct Radar: View {
    let points: [ChartPoint]
    let series: [String]

    var body: some View {
        let labels = Array(NSOrderedSet(array: points.map(\.label))) as? [String] ?? []
        let maxV = max(points.map(\.value).max() ?? 1, 1)
        Canvas { ctx, size in
            let c = CGPoint(x: size.width / 2, y: size.height / 2)
            let r = min(size.width, size.height) / 2 - 28
            let n = max(labels.count, 1)
            func pt(_ k: Int, _ v: Double) -> CGPoint {
                let a = -Double.pi / 2 + 2 * Double.pi * Double(k) / Double(n)
                return CGPoint(x: c.x + r * v / maxV * cos(a), y: c.y + r * v / maxV * sin(a))
            }
            for f in [1.0 / 3, 2.0 / 3, 1] {
                var p = Path()
                for k in 0..<n { k == 0 ? p.move(to: pt(k, maxV * f)) : p.addLine(to: pt(k, maxV * f)) }
                p.closeSubpath()
                ctx.stroke(p, with: .color(Theme.line))
            }
            for (k, l) in labels.enumerated() {
                ctx.draw(Text(l).font(.caption2).foregroundColor(Theme.ink3), at: pt(k, maxV * 1.18))
            }
            for (j, s) in series.enumerated() {
                var p = Path()
                for (k, l) in labels.enumerated() {
                    let v = points.first { $0.label == l && $0.series == s }?.value ?? 0
                    k == 0 ? p.move(to: pt(k, v)) : p.addLine(to: pt(k, v))
                }
                p.closeSubpath()
                let color = Theme.series[j % Theme.series.count]
                ctx.fill(p, with: .color(color.opacity(0.16)))
                ctx.stroke(p, with: .color(color), lineWidth: 1.5)
            }
        }
    }
}
