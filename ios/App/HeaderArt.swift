// The top of a project, in shades of one color and a few that go with it. The drawings are those of the
// website, see `web/src/headers`.

import SwiftUI
import WobboCore

/** The header that a project chose. */
struct LookHeader: View {
    @Environment(Space.self) private var space
    let look: Look
    let project: Project
    /** One that isn't saved yet. */
    var chosen: UIImage?
    @State private var loaded: UIImage?

    var body: some View {
        let color = projectColorHex(look.tint ?? project.color)
        ZStack {
            if look.header != "image" { HeaderArt(name: look.header ?? "", color: color) } else if let image = chosen ?? loaded {
                GeometryReader { area in
                    let size = image.size, scale = max(area.size.width / size.width, area.size.height / size.height)
                    let left = size.height * scale - area.size.height
                    Image(uiImage: image).resizable().frame(width: size.width * scale, height: size.height * scale)
                        .offset(x: (area.size.width - size.width * scale) / 2, y: -left * CGFloat(look.position ?? 50) / 100)
                }
            } else { Color(hex: color).opacity(0.3) }
        }
        .clipped().accessibilityHidden(true)
        .task(id: look.image) {
            guard chosen == nil, let image = look.image else { return }
            loaded = await space.picture(project.id, image).flatMap(UIImage.init)
        }
    }
}

func projectColorHex(_ name: String) -> String { String(format: "#%06x", projectColor(name)) }

private struct Shades {
    let low: Color
    private let all: [String: Color]
    subscript(_ name: String) -> Color { all[name] ?? .clear }

    init(_ hex: String, dark: Bool) {
        let night = "#12161a"
        func shade(_ base: String, _ nightly: Double, _ daily: Double) -> Color { Color(hex: mix(dark ? night : base, hex, dark ? nightly : daily)) }
        low = shade("#ffffff", 0.14, 0.11)
        all = [
            "near": shade("#1d2b29", 0.8, 0.82), "mid": shade("#ffffff", 0.57, 0.68), "far": shade("#ffffff", 0.38, 0.38), "sky": shade("#ffffff", 0.22, 0.18),
            "paper": Color(hex: dark ? mix("#cfd0cb", hex, 0.22) : "#fffdf8"), "glow": Color(hex: dark ? "#e8cf8b" : "#ffe09a"), "pop": Color(hex: dark ? "#cf7459" : "#f08a6c"),
        ]
    }
}

/** A drawing, as the shapes that it has. */
private struct Drawing {
    struct Shape {
        let shade: String
        let path: Path
        let opacity: Double
        /** For a line, instead of something filled. */
        let width: CGFloat?
    }
    let shapes: [Shape]

    @MainActor private static var known: [String: Drawing] = [:]
    @MainActor static func named(_ name: String) -> Drawing {
        if let drawing = known[name] { return drawing }
        // Only names from the list, as anything can come from a server.
        let url = headers[name].flatMap { Bundle.main.url(forResource: $0.name, withExtension: "json") }
        let all = url.flatMap { try? JSONSerialization.jsonObject(with: Data(contentsOf: $0)) } as? [[Any]] ?? []
        let drawing = Drawing(shapes: all.compactMap { each in
            guard each.count > 1, let shade = each[0] as? String, let path = each[1] as? String else { return nil }
            return Shape(shade: shade, path: Path(svg: path), opacity: each.count > 2 ? (each[2] as? Double ?? 1) : 1, width: each.count > 3 ? (each[3] as? Double).map { CGFloat($0) } : nil)
        })
        known[name] = drawing
        return drawing
    }
}

struct HeaderArt: View {
    @Environment(\.tones) private var tones
    let name: String
    let color: String

    var body: some View {
        let shades = Shades(color, dark: tones.dark), drawing = Drawing.named(name)
        Canvas { context, size in
            // Covers all of it. The rest falls off at the top and sides.
            let scale = max(size.width / 1600, size.height / 200)
            context.translateBy(x: (size.width - 1600 * scale) / 2, y: size.height - 200 * scale)
            context.scaleBy(x: scale, y: scale)
            for shape in drawing.shapes {
                let color = GraphicsContext.Shading.color(shades[shape.shade].opacity(shape.opacity))
                if let width = shape.width { context.stroke(shape.path, with: color, style: StrokeStyle(lineWidth: width, lineCap: .round, lineJoin: .round)) } else { context.fill(shape.path, with: color) }
            }
        }
        .background(LinearGradient(colors: [shades["sky"], shades.low], startPoint: .top, endPoint: .bottom)).clipped()
    }
}

struct Pen {
    let context: GraphicsContext

    func fill(_ path: String, _ color: Color, _ alpha: Double = 1) { context.fill(Path(svg: path), with: .color(color.opacity(alpha))) }
    func line(_ path: String, _ color: Color, _ width: CGFloat, _ alpha: Double = 1) {
        context.stroke(Path(svg: path), with: .color(color.opacity(alpha)), style: StrokeStyle(lineWidth: width, lineCap: .round, lineJoin: .round))
    }
    func dot(_ x: CGFloat, _ y: CGFloat, _ radius: CGFloat, _ color: Color, _ alpha: Double = 1) {
        context.fill(Path(ellipseIn: CGRect(x: x - radius, y: y - radius, width: radius * 2, height: radius * 2)), with: .color(color.opacity(alpha)))
    }
    func rect(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat, _ color: Color, corner: CGFloat = 0, _ alpha: Double = 1) {
        context.fill(Path(roundedRect: CGRect(x: x, y: y, width: width, height: height), cornerRadius: corner), with: .color(color.opacity(alpha)))
    }
    func at(_ x: CGFloat, _ y: CGFloat, turn: Double = 0, size: CGFloat = 1, _ draw: (Pen) -> Void) {
        var inner = context
        inner.translateBy(x: x, y: y)
        inner.rotate(by: .degrees(turn))
        inner.scaleBy(x: size, y: size)
        draw(Pen(context: inner))
    }
    func sun(_ x: CGFloat, _ y: CGFloat, _ radius: CGFloat, _ color: Color) {
        dot(x, y, radius * 1.6, color, 0.35)
        dot(x, y, radius, color)
    }
}

extension Path {
    /** From what an SVG has, for the drawings that the website has too. */
    init(svg text: String) {
        self.init()
        var scanner = Commands(text)
        var at = CGPoint.zero, start = CGPoint.zero, control: CGPoint?, before: Character = "M"
        while let command = scanner.command() {
            let relative = command.isLowercase, kind = Character(command.uppercased())
            func point() -> CGPoint {
                let x = scanner.number(), y = scanner.number()
                return relative ? CGPoint(x: at.x + x, y: at.y + y) : CGPoint(x: x, y: y)
            }
            /** Smooth curves go on in the direction of the one before. */
            func mirrored(_ kinds: String) -> CGPoint { kinds.contains(before) ? control.map { CGPoint(x: 2 * at.x - $0.x, y: 2 * at.y - $0.y) } ?? at : at }
            var next = at, bend: CGPoint?
            switch kind {
            case "M":
                next = point()
                move(to: next)
                start = next
            case "L":
                next = point()
                addLine(to: next)
            case "H":
                next.x = scanner.number() + (relative ? at.x : 0)
                addLine(to: next)
            case "V":
                next.y = scanner.number() + (relative ? at.y : 0)
                addLine(to: next)
            case "C", "S":
                let first = kind == "S" ? mirrored("CS") : point(), second = point()
                next = point()
                addCurve(to: next, control1: first, control2: second)
                bend = second
            case "Q", "T":
                let middle = kind == "T" ? mirrored("QT") : point()
                next = point()
                addQuadCurve(to: next, control: middle)
                bend = middle
            case "A":
                let radii = CGSize(width: scanner.number(), height: scanner.number()), turn = scanner.number()
                let large = scanner.number() != 0, sweep = scanner.number() != 0
                next = point()
                addArc(from: at, to: next, radii: radii, turn: turn, large: large, sweep: sweep)
            default:
                closeSubpath()
                next = start
            }
            (at, control, before) = (next, bend, kind)
        }
    }

    /** Part of an ellipse, which is a circle that is stretched. */
    private mutating func addArc(from start: CGPoint, to end: CGPoint, radii: CGSize, turn: CGFloat, large: Bool, sweep: Bool) {
        guard radii.width > 0, radii.height > 0 else { return addLine(to: end) }
        let stretch = CGAffineTransform(rotationAngle: turn * .pi / 180).scaledBy(x: radii.width, y: radii.height)
        let a = start.applying(stretch.inverted()), b = end.applying(stretch.inverted()), half = hypot(b.x - a.x, b.y - a.y) / 2
        guard half > 0 else { return }
        let radius = max(1, half), away = (radius * radius - half * half).squareRoot() * (large == sweep ? -1 : 1)
        let center = CGPoint(x: (a.x + b.x) / 2 - away * (b.y - a.y) / (2 * half), y: (a.y + b.y) / 2 + away * (b.x - a.x) / (2 * half))
        func angle(_ p: CGPoint) -> Angle { .radians(atan2(p.y - center.y, p.x - center.x)) }
        // In these coordinates, which go down, clockwise is the other way around.
        addArc(center: center, radius: radius, startAngle: angle(a), endAngle: angle(b), clockwise: !sweep, transform: stretch)
    }
}

/** Numbers and letters of a path. A letter counts for all numbers up to the next one. */
private struct Commands {
    private let text: [UInt8]
    private var at = 0
    private var last: Character?
    init(_ text: String) { self.text = Array(text.utf8) }

    private mutating func skip() { while at < text.count, text[at] == 32 || text[at] == 44 { at += 1 } }

    mutating func command() -> Character? {
        skip()
        guard at < text.count else { return nil }
        let byte = text[at]
        if byte >= 65 {
            at += 1
            last = Character(UnicodeScalar(byte))
            return last
        }
        // More numbers after moving are lines.
        if last == "M" { last = "L" } else if last == "m" { last = "l" }
        return last
    }

    mutating func number() -> CGFloat {
        skip()
        let start = at
        var dot = false
        while at < text.count {
            let byte = text[at]
            if byte == 46, !dot { dot = true } else if !(48...57).contains(byte), !(at == start && byte == 45) { break }
            at += 1
        }
        return Double(String(decoding: text[start..<at], as: UTF8.self)).map { CGFloat($0) } ?? 0
    }
}
