// How the app and projects can look. See `appearance.ts` and `looks.ts` in `web/src/lib`.

import Foundation

// Projects.

/** Everyone in the project sees the same. */
public struct Look: Codable, Equatable, Sendable {
    public var tint: String?
    /** One of `headers`, or `image` for a picture. */
    public var header: String?
    public var image: String?
    /** Which part of the picture to show, from 0 for the top to 100. */
    public var position: Int?
    /** Shown instead of the dot. */
    public var emoji: String?

    public init() {}
    public init(from decoder: Decoder) throws {
        let fields = try JSON(from: decoder).fields ?? [:]
        (tint, header, image, position, emoji) = (fields["tint"]?.text, fields["header"]?.text, fields["image"]?.text, fields["position"]?.number, fields["emoji"]?.text)
    }

    public func encode(to encoder: Encoder) throws { try fields.encode(to: encoder) }

    var fields: Fields { ["tint": JSON(tint), "header": JSON(header), "image": JSON(image), "position": position.map { JSON($0) } ?? .null, "emoji": JSON(emoji)] }
    public var isPlain: Bool { tint == nil && header == nil && emoji == nil }
    public var hasHeader: Bool { header.map { headers[$0] != nil } == true || (header == "image" && image != nil) }

    /** Without the picture, which stays with its project. */
    func withoutImage() -> Look? {
        var look = self
        if header == "image" { look.header = nil }
        (look.image, look.position) = (nil, nil)
        return look.isPlain ? nil : look
    }
}

/** To choose from right away. */
public let someHeaders = ["hills", "waves", "garden", "kitchen", "work", "confetti", "ribbons"]
public let lookEmoji = ["🏡", "🍳", "🌱", "🛒", "✈️", "🎉", "🎁", "📚", "💼", "💻", "🎨", "🎵", "⚽", "🚲", "🐾", "❤️"]

/** Hue and strength for each color. The lightness is always the same, so that text stays readable. */
private let tints: [String: (hue: Double, strength: Double)] = [
    "gray": (258, 0.35), "red": (23, 1), "orange": (53, 1), "yellow": (88, 1.1), "green": (143, 1), "teal": (184, 1), "blue": (255, 1), "purple": (298, 1), "pink": (348, 1), "brown": (66, 0.7),
]

// The app.

/** What someone chose for their own look. Only that is stored. */
public struct Appearance: Equatable, Sendable {
    public var light: [String: String] = [:]
    public var dark: [String: String] = [:]
    /** Of priorities and dates, see `signalNames`. The same in light and dark. */
    public var signals: [String: String] = [:]
    public var font: String?
    public var size: String?
    public var corners: String?
    public var density: String?
    /** How tasks in a list are set apart, with lines by default. */
    public var style: String?

    public init() {}
    /** Leaves out what isn't known or is the default. */
    public init(_ fields: Fields) {
        func colors(_ name: String, _ names: [(key: String, title: String)] = colorNames) -> [String: String] {
            (fields[name]?.fields ?? [:]).compactMapValues(\.text).filter { each in names.contains { $0.key == each.key } && isHex(each.value) }.mapValues { $0.lowercased() }
        }
        func pick(_ name: String, _ options: [String]) -> String? { fields[name]?.text.flatMap { options.contains($0) ? $0 : nil } }
        light = colors("light")
        dark = colors("dark")
        signals = colors("signals", signalNames)
        font = pick("font", fonts.dropFirst().map(\.name))
        size = pick("size", sizes.filter { $0 != "normal" })
        corners = pick("corners", ["square", "round"])
        density = pick("density", ["compact", "roomy"])
        style = pick("style", ["plain", "cards"])
    }

    init(light: [String: String], dark: [String: String], font: String? = nil, corners: String? = nil, style: String? = nil) {
        (self.light, self.dark, self.font, self.corners, self.style) = (light, dark, font, corners, style)
    }

    public var fields: Fields {
        var all: Fields = [:]
        if !light.isEmpty { all["light"] = .object(light.mapValues(JSON.string)) }
        if !dark.isEmpty { all["dark"] = .object(dark.mapValues(JSON.string)) }
        if !signals.isEmpty { all["signals"] = .object(signals.mapValues(JSON.string)) }
        for (name, value) in [("font", font), ("size", size), ("corners", corners), ("density", density), ("style", style)] { if let value { all[name] = .string(value) } }
        return all
    }
    /** To share it, and the other way around. */
    public var text: String { (try? String(decoding: JSONEncoder().encode(fields), as: UTF8.self)) ?? "" }
    public init?(text: String) {
        guard let fields = try? JSONDecoder().decode(Fields.self, from: Data(text.utf8)) else { return nil }
        self.init(fields)
        if self == Appearance() { return nil }
    }
}

public let colorNames: [(key: String, title: String)] = [("background", "Background"), ("sidebar", "Sidebar"), ("tasks", "Tasks"), ("text", "Text"), ("accent", "Accent")]
public let signalNames: [(key: String, title: String)] = [("p1", "Urgent"), ("p2", "High"), ("p3", "Medium"), ("overdue", "Overdue"), ("today", "Today"), ("tomorrow", "Tomorrow")]
public let signalSets: [(name: String, signals: [String: String])] = [
    ("Calm", ["p1": "#b0605c", "p2": "#a98350", "p3": "#64849f", "overdue": "#b0605c", "today": "#4f7f6c", "tomorrow": "#74797f"]),
    ("Bright", ["p1": "#e3002b", "p2": "#ff7a00", "p3": "#0a7cff", "overdue": "#e3002b", "today": "#00934a", "tomorrow": "#8a3ffc"]),
    ("Easy to tell apart", ["p1": "#d55e00", "p2": "#e69f00", "p3": "#0072b2", "overdue": "#d55e00", "today": "#0072b2", "tomorrow": "#a8568a"]),
]
public let fonts: [(name: String, title: String)] = [
    ("system", "Standard"), ("inter", "Inter"), ("rounded", "Nunito"), ("serif", "Merriweather"), ("literata", "Literata"), ("legible", "Atkinson"), ("mono", "JetBrains Mono"),
]
public let sizes = ["small", "normal", "large", "larger", "largest"]
public let accents = ["green", "apricot", "blue", "violet", "rose", "amber", "slate"]

public let presets: [(name: String, look: Appearance)] = [
    ("Paper", Appearance(
        light: ["background": "#fbf8f1", "sidebar": "#f1ebdf", "text": "#33302a", "accent": "#8a4b2a"],
        dark: ["background": "#24211c", "sidebar": "#1d1a16", "text": "#ebe5d9", "accent": "#e0a884"], font: "serif")),
    ("Sepia", Appearance(
        light: ["background": "#f3e7cf", "sidebar": "#e8d8b8", "tasks": "#faf1de", "text": "#4a3621", "accent": "#8b4a12"],
        dark: ["background": "#2b2116", "sidebar": "#231a10", "tasks": "#382b1d", "text": "#ecdcc0", "accent": "#e3aa67"], style: "cards")),
    ("Midnight", Appearance(
        light: ["background": "#f3f6fd", "sidebar": "#16203a", "text": "#1b2440", "accent": "#3a55c4"],
        dark: ["background": "#0c1222", "sidebar": "#080c18", "tasks": "#141c33", "text": "#dbe3f7", "accent": "#93aaff"])),
    ("Bubblegum", Appearance(
        light: ["background": "#fff3f8", "sidebar": "#ffe2ee", "tasks": "#ffffff", "text": "#47203a", "accent": "#c02a78"],
        dark: ["background": "#2a1524", "sidebar": "#21101c", "tasks": "#3a1f32", "text": "#f8dfec", "accent": "#ff96c5"], font: "rounded", corners: "round", style: "cards")),
    ("High contrast", Appearance(
        light: ["background": "#ffffff", "sidebar": "#ffffff", "text": "#000000", "accent": "#0b2fb0"],
        dark: ["background": "#000000", "sidebar": "#000000", "text": "#ffffff", "accent": "#ffe04a"], font: "legible")),
]

/** Something for light mode that fits a color chosen for dark mode, or the other way around. */
private func translate(_ key: String, _ color: String, dark: Bool) -> String {
    let (l, c, h) = { ($0.l, $0.c, $0.h) }(toLch(color))
    if key == "accent" { return fromLch(dark ? max(l, 0.76) : min(l, 0.5), c, h) }
    if key == "text" { return (l > 0.6) == dark ? color : fromLch(dark ? 0.93 : 0.27, min(c, 0.05), h) }
    if (l < 0.6) == dark { return color }
    // Tasks stand out by being lighter than what is around them.
    return dark ? fromLch(key == "tasks" ? 0.31 : min(0.3, 0.19 + (1 - l) * 0.4), min(c, 0.045), h) : fromLch(max(0.9, 0.985 - l * 0.12), min(c, 0.035), h)
}

/** What applies in this mode. Follows the other mode for what isn't chosen. */
public func colorsFor(_ look: Appearance, dark: Bool) -> [String: String] {
    let own = dark ? look.dark : look.light, other = dark ? look.light : look.dark
    return Dictionary(uniqueKeysWithValues: colorNames.compactMap { each in (own[each.key] ?? other[each.key].map { translate(each.key, $0, dark: dark) }).map { (each.key, $0) } })
}

private let accentColors: [String: (hue: Double, tint: Double, light: String, dark: String)] = [
    "green": (140, 1, "#4c6b35", "#93c08f"), "apricot": (62, 1, "#784b2e", "#ffb27d"), "blue": (254, 1, "#2766b8", "#7fb2f0"), "violet": (298, 1, "#6d4bb5", "#b39bea"),
    "rose": (357, 1, "#b03468", "#ef93b7"), "amber": (78, 1, "#8f5a00", "#e0b04f"), "slate": (250, 0.6, "#4a5866", "#aebccb"),
]
/** For buttons in the light, if what can be read as text looks different. */
private let fills = ["apricot": "#ffa566"]
/** As it is on buttons. */
public func accentColor(_ name: String, dark: Bool) -> String {
    let accent = accentColors[name] ?? accentColors["green"]!
    return dark ? accent.dark : fills[name] ?? accent.light
}

/** All colors for whatever is on a background, as `#rrggbb`. */
public struct Palette: Equatable, Sendable {
    public var dark: Bool
    public var background, side, raised, hover, text, muted, line, lineSoft: String
    public var accent, accentSoft, onAccent, today, danger, soon: String
    /** Of buttons and such, with `onAccent` on it. The same as the accent, unless that can only be read as text in another shade. */
    public var fill: String
    /** From urgent to none. */
    public var priorities: [String]
    /** What someone chose for dates instead of `danger` and `soon`. */
    private var late, next: String?
    public var overdue: String { late ?? danger }
    public var tomorrow: String { next ?? soon }

    init(
        dark: Bool, background: String, side: String, raised: String, hover: String, text: String, muted: String, line: String, lineSoft: String,
        accent: String, accentSoft: String, onAccent: String, today: String, danger: String, soon: String, priorities: [String]
    ) {
        (self.dark, self.background, self.side, self.raised, self.hover, self.text, self.muted, self.line, self.lineSoft) = (dark, background, side, raised, hover, text, muted, line, lineSoft)
        (self.accent, self.accentSoft, self.onAccent, self.today, self.danger, self.soon, self.priorities) = (accent, accentSoft, onAccent, today, danger, soon, priorities)
        fill = accent
    }

    /** With the colors that someone chose, in a shade that can be read here. Priorities are circles and flags, and dates are text. */
    func with(_ signals: [String: String]) -> Palette {
        var all = self
        func shade(_ key: String) -> String? { signals[key].map { readable($0, on: background, key.hasPrefix("p") ? 3 : 4.5) } }
        for i in 0..<3 { all.priorities[i] = shade("p\(i + 1)") ?? priorities[i] }
        (all.late, all.next, all.today) = (shade("overdue"), shade("tomorrow"), shade("today") ?? today)
        return all
    }
    /** What priorities and dates look like, in the order of `signalNames`. */
    public var signals: [String] { priorities.prefix(3) + [overdue, today, tomorrow] }
}

public func onAccent(_ accent: String) -> String { isDark(accent) ? "#ffffff" : fromLch(0.2, 0.03, toLch(accent).h) }

/** The usual colors, which lean towards the accent. The same as in `app.css`. */
private func standard(dark: Bool, hue: Double, tint: Double, accent: String) -> Palette {
    func shade(_ light: (Double, Double), _ night: (Double, Double)) -> String { dark ? fromLch(night.0, night.1 * tint, hue) : fromLch(light.0, light.1 * tint, hue) }
    let background = dark ? fromLch(0.235, 0.0094 * tint, hue) : "#ffffff"
    return Palette(
        dark: dark, background: background, side: shade((0.970, 0.0062), (0.213, 0.0096)), raised: dark ? fromLch(0.280, 0.0110 * tint, hue) : "#ffffff", hover: shade((0.949, 0.0100), (0.318, 0.0153)),
        text: shade((0.256, 0.0180), (0.930, 0.0090)), muted: shade((0.500, 0.0236), (0.708, 0.0221)), line: shade((0.916, 0.0114), (0.348, 0.0178)), lineSoft: shade((0.949, 0.0075), (0.306, 0.0155)),
        accent: accent, accentSoft: mix(background, accent, dark ? 0.17 : 0.13), onAccent: onAccent(accent), today: accent, danger: dark ? "#f08482" : "#ad2c30", soon: dark ? "#dfb45c" : "#8a5a00",
        priorities: [dark ? "#f07b79" : "#cf3e40", dark ? "#f0a05c" : "#d2701f", dark ? "#7bb0ee" : "#3176c9", shade((0.635, 0.0209), (0.619, 0.0228))]
    )
}

/** All colors for a background that someone chose. */
private func surface(_ background: String, _ text: String?, _ accent: String) -> Palette {
    let dark = isDark(background), lch = toLch(background)
    let ink = text ?? readable(fromLch(dark ? 0.93 : 0.256, min(lch.c, 0.02), lch.h), on: background, 4.5)
    func toward(_ part: Double) -> String { mix(background, ink, part) }
    // On black, small steps can't be seen.
    let lift = dark ? max(0, 0.2 - lch.l) * 0.7 : 0
    let raised = fromLch(min(1, lch.l + (dark ? 0.045 + lift : 0.03)), lch.c, lch.h)
    let side = dark ? fromLch(max(0, lch.l - 0.022), lch.c, lch.h) : toward(0.035), hover = toward(lift + (dark ? 0.12 : 0.08))
    // Someone who chose black on white wants clear lines too.
    let strong = contrast(ink, background) > 20, least = strong ? 7.0 : 4.5
    var part = dark ? 0.68 : 0.62
    while part < 1, [background, side, raised, hover].contains(where: { contrast(toward(part), $0) < least }) { part += 0.04 }
    let muted = toward(min(1, part))
    // Has text in both of these on it.
    var soft = 0.17 + lift
    while soft > 0.08, [accent, muted].contains(where: { contrast($0, mix(background, accent, soft)) < 4.5 }) { soft -= 0.01 }
    func signal(_ light: String, _ night: String, _ least: Double) -> String { readable(dark ? night : light, on: background, least) }
    return Palette(
        dark: dark, background: background, side: side, raised: raised, hover: hover, text: ink, muted: muted,
        line: toward(strong ? 0.4 : lift + (dark ? 0.16 : 0.115)), lineSoft: toward(strong ? 0.28 : lift + (dark ? 0.1 : 0.07)),
        accent: accent, accentSoft: mix(background, accent, soft), onAccent: onAccent(accent), today: readable(accent, on: background, 4.5),
        danger: signal("#ad2c30", "#f08482", 4.5), soon: signal("#8a5a00", "#dfb45c", 4.5),
        priorities: [signal("#cf3e40", "#f07b79", 3), signal("#d2701f", "#f0a05c", 3), signal("#3176c9", "#7bb0ee", 3), toward(0.48)]
    )
}

/** For the page, the menu and tasks. The last one is only there when its background was chosen. */
public struct Palettes: Equatable, Sendable { public var page: Palette, side: Palette, tasks: Palette? }

public func palettes(_ look: Appearance, dark: Bool, accent name: String) -> Palettes {
    let colors = colorsFor(look, dark: dark), named = accentColors[name] ?? accentColors["green"]!
    let background = colors["background"] ?? (dark ? fromLch(0.235, 0.0094 * named.tint, named.hue) : "#ffffff")
    let text = colors["text"].map { readable($0, on: background, 3) }
    func accentOn(_ surface: String, _ least: Double) -> String { readable(colors["accent"] ?? (isDark(surface) ? named.dark : named.light), on: surface, least) }
    let accent = accentOn(background, colors["accent"] != nil ? 1.6 : 3)
    var page: Palette
    if colors["background"] != nil || colors["text"] != nil { page = surface(background, text, accent) } else if colors["accent"] != nil {
        let lch = toLch(accent)
        page = standard(dark: dark, hue: lch.h, tint: min(1, lch.c / 0.06), accent: accent)
    } else { page = standard(dark: dark, hue: named.hue, tint: named.tint, accent: accent) }
    // Text that can't be read here is only for the rest of the page.
    func part(_ key: String) -> Palette? { colors[key].map { color in surface(color, text.flatMap { contrast($0, color) >= 4.5 ? $0 : nil }, accentOn(color, 5.3)) } }
    var side = page
    side.background = page.side
    func filled(_ palette: Palette) -> Palette {
        guard let fill = fills[name], colors["accent"] == nil, !isDark(palette.background) else { return palette }
        var next = palette
        next.fill = readable(fill, on: palette.background, 1.6)
        next.onAccent = onAccent(next.fill)
        return next
    }
    return Palettes(page: filled(page.with(look.signals)), side: filled((part("sidebar") ?? side).with(look.signals)), tasks: part("tasks").map { filled($0.with(look.signals)) })
}

extension Palette {
    /** What is in a project that has a tint of its own. Text keeps the contrast that it has elsewhere. */
    public func tinted(_ name: String?) -> Palette {
        guard let name, let (hue, strength) = tints[name] else { return self }
        func shade(_ light: (Double, Double), _ night: (Double, Double)) -> String { dark ? fromLch(night.0, night.1 * strength, hue) : fromLch(light.0, light.1 * strength, hue) }
        var next = self
        next.background = shade((0.974, 0.016), (0.238, 0.024))
        next.raised = dark ? shade((1, 0), (0.282, 0.028)) : "#ffffff"
        next.hover = shade((0.926, 0.030), (0.325, 0.034))
        next.line = shade((0.886, 0.026), (0.365, 0.032))
        next.lineSoft = shade((0.920, 0.022), (0.318, 0.028))
        next.muted = shade((0.480, 0.032), (0.725, 0.026))
        next.accentSoft = mix(next.background, accent, dark ? 0.17 : 0.13)
        return next
    }
}

/** Only what someone changed in `mine` since `before`, in how it looks `now`, as others can change it meanwhile. */
public func mergeLook(_ before: Look?, _ mine: Look?, _ now: Look?) -> Look? {
    let before = before ?? Look(), mine = mine ?? Look(), now = now ?? Look()
    let sameHeader = mine.header == before.header && mine.image == before.image && (mine.position ?? 0) == (before.position ?? 0)
    var look = sameHeader ? now : mine
    look.tint = mine.tint == before.tint ? now.tint : mine.tint
    look.emoji = mine.emoji == before.emoji ? now.emoji : mine.emoji
    return look.isPlain ? nil : look
}
