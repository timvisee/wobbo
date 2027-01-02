// What someone chose about how everything looks, see `Looks.swift` in the core.

import CoreText
import SwiftUI
import WobboCore

/** The colors of a surface and what is on it. */
struct Tones: Equatable {
    let palette: Palette
    var dark: Bool { palette.dark }
    var background: Color { Color(hex: palette.background) }
    var raised: Color { Color(hex: palette.raised) }
    var hover: Color { Color(hex: palette.hover) }
    var text: Color { Color(hex: palette.text) }
    var muted: Color { Color(hex: palette.muted) }
    var line: Color { Color(hex: palette.line) }
    var accent: Color { Color(hex: palette.accent) }
    var accentSoft: Color { Color(hex: palette.accentSoft) }
    var fill: Color { Color(hex: palette.fill) }
    var onAccent: Color { Color(hex: palette.onAccent) }
    var today: Color { Color(hex: palette.today) }
    var danger: Color { Color(hex: palette.danger) }
    var overdue: Color { Color(hex: palette.overdue) }
    var tomorrow: Color { Color(hex: palette.tomorrow) }
    var soon: Color { Color(hex: palette.soon) }
    func priority(_ level: Int) -> Color { Color(hex: palette.priorities[min(4, max(1, level)) - 1]) }

    /** Clear enough to read on the background. */
    @MainActor func label(_ name: String, _ state: Overview) -> Color {
        let color = projectColor(state.label(name)?.color ?? "gray"), key = "\(color) \(palette.background)"
        if let known = Self.labels[key] { return known }
        let shade = Color(hex: readable("#" + String(format: "%06x", color), on: palette.background, 4.5))
        Self.labels[key] = shade
        return shade
    }
    @MainActor private static var labels: [String: Color] = [:]

    @MainActor private static var tinted: [String: Tones] = [:]
    /** With the background of a project that has one. */
    @MainActor func tinted(_ tint: String?) -> Tones {
        guard let tint else { return self }
        let key = "\(tint) \(palette.dark) \(palette.background) \(palette.accent) \(palette.signals.joined())"
        if let known = Self.tinted[key] { return known }
        let tones = Tones(palette: palette.tinted(tint))
        if Self.tinted.count > 50 { Self.tinted = [:] }
        Self.tinted[key] = tones
        return tones
    }
}

struct Theme: Equatable {
    let page: Tones
    let side: Tones
    /** Only when someone chose a background for tasks. */
    let tasks: Tones?
    let look: Appearance

    /** To multiply the radius of corners with. */
    var round: CGFloat { look.corners == "square" ? 0 : look.corners == "round" ? 1.8 : 1 }
    var rowPadding: CGFloat { look.density == "compact" ? 3 : look.density == "roomy" ? 11 : 7 }
    var hasCards: Bool { look.style == "cards" }

    @MainActor private static var last: (look: Appearance, dark: Bool, accent: String, theme: Theme)?
    @MainActor static func of(_ look: Appearance, dark: Bool, accent: String) -> Theme {
        if let last, last.look == look, last.dark == dark, last.accent == accent { return last.theme }
        let all = palettes(look, dark: dark, accent: accent)
        let theme = Theme(page: Tones(palette: all.page), side: Tones(palette: all.side), tasks: all.tasks.map(Tones.init), look: look)
        last = (look, dark, accent, theme)
        return theme
    }
}

private let usual = { let all = palettes(Appearance(), dark: false, accent: "green"); return Theme(page: Tones(palette: all.page), side: Tones(palette: all.side), tasks: nil, look: Appearance()) }()

extension EnvironmentValues {
    @Entry var theme: Theme = usual
    @Entry var tones: Tones = usual.page
}

extension Color {
    init(hex: String) { self.init(rgb: UInt32(hex.dropFirst(), radix: 16) ?? 0) }
    var hex: String {
        var (r, g, b): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
        UIColor(self).getRed(&r, green: &g, blue: &b, alpha: nil)
        func part(_ value: CGFloat) -> Int { Int((min(1, max(0, value)) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", part(r), part(g), part(b))
    }
}

/** Everything of an account, in the look that someone chose. */
private struct Themed: ViewModifier {
    @Environment(\.isNight) private var isNight
    @Environment(\.dynamicTypeSize) private var size
    let look: Appearance
    let accent: String

    func body(content: Content) -> some View {
        let theme = Theme.of(look, dark: isNight, accent: accent)
        let steps = ["small": -1, "large": 1, "larger": 2, "largest": 3][look.size ?? ""] ?? 0
        let all = DynamicTypeSize.allCases, index = (all.firstIndex(of: size) ?? 3) + steps
        content.environment(\.theme, theme).environment(\.tones, theme.page).tint(theme.page.accent).dynamicTypeSize(all[min(all.count - 1, max(0, index))])
    }
}

/** A page or sheet, in the colors that apply there. */
private struct Surface: ViewModifier {
    @Environment(\.theme) private var theme
    let tones: Tones

    func body(content: Content) -> some View {
        content
            .scrollContentBackground(.hidden).background(tones.background.ignoresSafeArea())
            .modifier(OwnFont()).foregroundStyle(tones.text, tones.muted).tint(tones.accent)
            .environment(\.tones, tones)
            // A background can be dark in light mode, and then the system has to draw on it in white.
            .environment(\.colorScheme, tones.dark ? .dark : .light).toolbarColorScheme(tones.dark ? .dark : .light, for: .navigationBar)
    }
}

/** Makes the window light or dark, as menus only look at that. A background can be dark in light mode. */
struct WindowStyle: UIViewRepresentable {
    let isDark: Bool
    /** What the system itself asks for, which the window then no longer tells. */
    @Binding var isSystemDark: Bool

    final class Finder: UIView {
        var isDark = false { didSet { apply() } }
        var tell: ((Bool) -> Void)?
        private weak var scene: UIWindowScene?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            apply()
            guard let scene = window?.windowScene, scene !== self.scene else { return }
            self.scene = scene
            scene.registerForTraitChanges([UITraitUserInterfaceStyle.self]) { [weak self] (scene: UIWindowScene, _) in self?.tell?(scene.traitCollection.userInterfaceStyle == .dark) }
            let now = scene.traitCollection.userInterfaceStyle == .dark
            DispatchQueue.main.async { [weak self] in self?.tell?(now) }
        }

        private func apply() {
            let style: UIUserInterfaceStyle = isDark ? .dark : .light
            if let window, window.overrideUserInterfaceStyle != style { window.overrideUserInterfaceStyle = style }
        }
    }

    func makeUIView(context: Context) -> Finder {
        let view = Finder()
        view.isUserInteractionEnabled = false
        return view
    }

    func updateUIView(_ view: Finder, context: Context) {
        view.tell = { if isSystemDark != $0 { isSystemDark = $0 } }
        view.isDark = isDark
    }
}

extension View {
    func themed(_ look: Appearance, accent: String) -> some View { modifier(Themed(look: look, accent: accent)) }
    func surface(_ tones: Tones) -> some View { modifier(Surface(tones: tones)) }
}

/** For text that doesn't say what it is. Without an own font, the system knows best. */
private struct OwnFont: ViewModifier {
    @Environment(\.theme) private var theme
    @ViewBuilder func body(content: Content) -> some View { if theme.look.font == nil { content } else { content.type(.body) } }
}

/** Below a group of settings. */
struct Footnote: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View { Text(text).type(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
}

/** A list that fills the page. */
struct PageList<Content: View>: View {
    @Environment(\.tones) private var tones
    @ViewBuilder let content: Content

    var body: some View {
        List { Group { content }.listRowBackground(Color.clear).listRowSeparatorTint(tones.line) }
            .listStyle(.plain).environment(\.defaultMinListRowHeight, 10).surface(tones)
    }
}

extension Tones {
    /** Of a page with groups. Those can't be seen on one that is as white as they are. */
    var around: Tones {
        var palette = palette
        if palette.background == palette.raised { palette.background = palette.side }
        return Tones(palette: palette)
    }
}

/** A form, or a list in groups. */
struct PageForm<Content: View>: View {
    @Environment(\.tones) private var tones
    @ViewBuilder let content: Content

    var body: some View {
        List { Group { content }.listRowBackground(tones.raised).listRowSeparatorTint(tones.line) }.listStyle(.insetGrouped).surface(tones.around)
    }
}

/** The background and space of a task in a list. */
private struct TaskRowStyle: ViewModifier {
    @Environment(\.theme) private var theme
    @Environment(\.tones) private var tones
    /** In a group of a form, which has a background already. */
    let isGrouped: Bool

    func body(content: Content) -> some View {
        let own = isGrouped ? nil : theme.tasks, tones = own ?? tones, cards = theme.hasCards && !isGrouped, side: CGFloat = cards ? 24 : 16
        content
            .listRowInsets(EdgeInsets(top: theme.rowPadding + (cards ? 4 : 0), leading: side, bottom: theme.rowPadding + (cards ? 4 : 0), trailing: side))
            .listRowBackground(background(tones, own: own != nil, cards: cards))
            .listRowSeparator(theme.look.style == nil || isGrouped ? .automatic : .hidden)
            .foregroundStyle(tones.text, tones.muted).environment(\.tones, tones)
    }

    @ViewBuilder private func background(_ tones: Tones, own: Bool, cards: Bool) -> some View {
        if cards {
            RoundedRectangle(cornerRadius: 12 * theme.round).fill(own ? tones.background : tones.raised)
                .overlay { RoundedRectangle(cornerRadius: 12 * theme.round).strokeBorder(tones.line, lineWidth: 1) }
                .padding(.horizontal, 12).padding(.vertical, 3)
        } else if isGrouped { tones.raised } else if own { tones.background } else { Color.clear }
    }
}
extension View {
    func taskRow(isGrouped: Bool) -> some View { modifier(TaskRowStyle(isGrouped: isGrouped)) }
}

// Fonts. They have all weights in one file, which the system only uses when asked like this.

private let files: [String: String] = [
    "inter": "Inter-Regular", "rounded": "Nunito-ExtraLight", "serif": "Merriweather-Light", "literata": "Literata-Regular", "legible": "AtkinsonHyperlegibleNext-Regular", "mono": "JetBrainsMono-Regular",
]
private let points: [Font.TextStyle: CGFloat] = [.title: 28, .title2: 22, .title3: 20, .headline: 17, .body: 17, .subheadline: 15, .footnote: 13, .caption: 12]
private let weights: [Font.Weight: Int] = [.regular: 400, .medium: 500, .semibold: 600, .bold: 700]

@MainActor private var made: [String: Font] = [:]
@MainActor func fontNamed(_ name: String?, size: CGFloat, weight: Font.Weight = .regular) -> Font? {
    guard let name, let file = files[name] else { return nil }
    let key = "\(name) \(size) \(weights[weight] ?? 400)"
    if let font = made[key] { return font }
    // “wght”, the axis for how bold it is.
    let variation = [0x7767_6874: weights[weight] ?? 400]
    let descriptor = CTFontDescriptorCreateWithAttributes([kCTFontNameAttribute: file, kCTFontVariationAttribute: variation] as CFDictionary)
    let font = Font(CTFontCreateWithFontDescriptor(descriptor, size, nil))
    made[key] = font
    return font
}

private struct Typed: ViewModifier {
    @Environment(\.theme) private var theme
    @ScaledMetric private var size: CGFloat
    let style: Font.TextStyle
    let weight: Font.Weight

    init(_ style: Font.TextStyle, _ weight: Font.Weight) {
        self.style = style
        self.weight = weight
        _size = ScaledMetric(wrappedValue: points[style] ?? 17, relativeTo: style)
    }

    func body(content: Content) -> some View { content.font(fontNamed(theme.look.font, size: size, weight: weight) ?? .system(style, weight: weight)) }
}
extension View {
    /** Like `font`, in the one that someone chose. */
    func type(_ style: Font.TextStyle, _ weight: Font.Weight? = nil) -> some View { modifier(Typed(style, weight ?? (style == .headline ? .semibold : .regular))) }
}

/** Above a group of tasks. */
struct Heading: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View { Text(text).type(.subheadline, .semibold).textCase(nil) }
}
