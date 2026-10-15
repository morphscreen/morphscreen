// Forms: every field writes its value, typed as spec/format.md says, into
// the form it's in; a Button inside the form submits them.

import Observation
import SwiftUI

@Observable
public final class FormState {
    let node: UINode
    var values: [String: FieldValue] = [:]

    init(node: UINode) { self.node = node }

    func submit(button: String) -> Action {
        .submit(node: node.id, form: node.attr("name") ?? "", button: button, fields: values)
    }
}

/// A field's key in the submitted values: its name, or its label as a slug.
func fieldName(_ node: UINode) -> String {
    if let n = node.attr("name"), !n.isEmpty { return n }
    let label = (node.attr("label") ?? "field").lowercased()
    var out = "", dash = false
    for c in label {
        if c.isASCII && (c.isLetter || c.isNumber) {
            if dash && !out.isEmpty { out.append("-") }
            dash = false
            out.append(c)
        } else {
            dash = true
        }
    }
    return out
}

func options(_ v: String?) -> [String] {
    (v ?? "").split(separator: "|").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
}

struct FormView: View {
    let node: UINode
    @State private var state: FormState?

    var body: some View {
        Children(nodes: node.children)
            .environment(state ?? FormState(node: node))
            .onAppear { if state == nil { state = FormState(node: node) } }
    }
}

/// A label above a control, with an optional hint under it.
struct Labeled<Content: View>: View {
    let label: String
    let hint: String?
    var required = false
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !label.isEmpty {
                Text(label + (required ? " *" : "")).font(.footnote.weight(.semibold))
            }
            content
            if let hint, !hint.isEmpty { Text(hint).font(.caption).foregroundColor(Theme.ink3) }
        }
    }
}

struct FieldStyle: ViewModifier {
    func body(content: Content) -> some View {
        content
            .padding(.horizontal, 10)
            .frame(minHeight: 38)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.radius))
            .overlay(RoundedRectangle(cornerRadius: Theme.radius).stroke(Theme.line2))
    }
}

struct FieldView: View {
    let node: UINode
    @Environment(FormState.self) private var form: FormState?
    @State private var text = ""
    @State private var number = 0.0
    @State private var on = false
    @State private var chosen: Set<String> = []
    @State private var date = Date()

    private var key: String { fieldName(node) }

    private func set(_ v: FieldValue) { form?.values[key] = v }

    var body: some View {
        let label = node.attr("label") ?? ""
        let hint = node.attr("hint")
        let required = node.flag("required")
        Group {
            switch node.type {
            case "Input":
                Labeled(label: label, hint: hint, required: required) {
                    TextField(node.attr("placeholder") ?? "", text: $text)
                        .textFieldStyle(.plain)
                        .modifier(FieldStyle())
                        #if os(iOS)
                        .keyboardType(keyboard)
                        .textInputAutocapitalization(node.attr("type") == "email" || node.attr("type") == "url" ? .never : .sentences)
                        #endif
                }
                .onChange(of: text) { set(.text(text)) }
                .onAppear { text = node.attr("value") ?? ""; if !text.isEmpty { set(.text(text)) } }
            case "TextArea":
                Labeled(label: label, hint: hint, required: required) {
                    TextField(node.attr("placeholder") ?? "", text: $text, axis: .vertical)
                        .lineLimit(Int(node.attr("rows") ?? "3") ?? 3, reservesSpace: true)
                        .textFieldStyle(.plain)
                        .padding(.vertical, Tokens.s2)
                        .modifier(FieldStyle())
                }
                .onChange(of: text) { set(.text(text)) }
                .onAppear { text = node.attr("value") ?? "" }
            case "Select":
                Labeled(label: label, hint: hint, required: required) {
                    Picker(node.attr("placeholder") ?? label, selection: $text) {
                        if let p = node.attr("placeholder") { Text(p).tag("") }
                        ForEach(options(node.attr("options")), id: \.self) { Text($0).tag($0) }
                    }
                    .labelsHidden()
                    .tint(Theme.ink)
                }
                .onChange(of: text) { set(.text(text)) }
                .onAppear { text = node.attr("value") ?? "" }
            case "Date":
                Labeled(label: label, hint: hint, required: required) {
                    DatePicker("", selection: $date, displayedComponents: .date).labelsHidden()
                }
                .onChange(of: date) { set(.text(ISO8601DateFormatter.string(from: date, timeZone: .current, formatOptions: [.withFullDate]))) }
            case "Slider":
                let lo = Double(node.attr("min") ?? "0") ?? 0, hi = Double(node.attr("max") ?? "100") ?? 100
                Labeled(label: label, hint: hint) {
                    if hi > lo {
                        Slider(value: $number, in: lo...hi, step: max(Double(node.attr("step") ?? "1") ?? 1, (hi - lo) / 10_000))
                            .tint(Theme.ink)
                        HStack { Text(node.attr("min") ?? ""); Spacer(); Text(node.attr("max") ?? "") }
                            .font(.caption).foregroundColor(Theme.ink3).monospacedDigit()
                    } else {
                        Slider(value: .constant(0), in: 0...1).disabled(true)
                    }
                }
                .onChange(of: number) { set(.number(number)) }
                .onAppear { number = min(max(Double(node.attr("value") ?? "") ?? lo, lo), max(hi, lo)) }
            case "Checkboxes":
                Labeled(label: label, hint: hint, required: required) {
                    ForEach(options(node.attr("options")), id: \.self) { o in
                        Toggle(o, isOn: Binding(get: { chosen.contains(o) }, set: { if $0 { chosen.insert(o) } else { chosen.remove(o) } }))
                            .toggleStyle(CheckboxStyle())
                    }
                }
                .onChange(of: chosen) { set(.list(options(node.attr("options")).filter(chosen.contains))) }
                .onAppear { chosen = Set(options(node.attr("value"))) }
            case "Radio":
                Labeled(label: label, hint: hint, required: required) {
                    ForEach(options(node.attr("options")), id: \.self) { o in
                        Button { text = o } label: {
                            HStack(spacing: 9) {
                                Image(systemName: text == o ? "largecircle.fill.circle" : "circle").foregroundColor(text == o ? Theme.ink : Theme.ink3)
                                Text(o)
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }
                .onChange(of: text) { set(.text(text)) }
                .onAppear { text = node.attr("value") ?? "" }
            case "Switch":
                Toggle(label, isOn: $on).tint(Theme.ink)
                    .onChange(of: on) { set(.bool(on)) }
                    .onAppear { on = node.flag("value") }
            default:
                EmptyView()
            }
        }
    }

    #if os(iOS)
    private var keyboard: UIKeyboardType {
        switch node.attr("type") {
        case "email": return .emailAddress
        case "number": return .decimalPad
        case "tel": return .phonePad
        case "url": return .URL
        default: return .default
        }
    }
    #endif
}

struct CheckboxStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button { configuration.isOn.toggle() } label: {
            HStack(spacing: 9) {
                Image(systemName: configuration.isOn ? "checkmark.square.fill" : "square").foregroundColor(configuration.isOn ? Theme.ink : Theme.ink3)
                configuration.label
            }
        }
        .buttonStyle(.plain)
    }
}
