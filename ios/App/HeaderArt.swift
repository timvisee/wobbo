// The top of a project, in shades of one color. Drawn the same as on the website, see `HeaderArt.svelte`.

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
    let near, mid, far, sky, paper, glow: Color

    init(_ hex: String, dark: Bool) {
        let night = "#12161a"
        near = Color(hex: mix(dark ? night : "#1d2b29", hex, dark ? 0.8 : 0.82))
        mid = Color(hex: mix(dark ? night : "#ffffff", hex, dark ? 0.57 : 0.68))
        far = Color(hex: mix(dark ? night : "#ffffff", hex, 0.38))
        sky = Color(hex: mix(dark ? night : "#ffffff", hex, dark ? 0.22 : 0.18))
        paper = Color(hex: dark ? mix("#cfd0cb", hex, 0.22) : "#fffdf8")
        glow = Color(hex: dark ? "#f0dc9f" : "#ffe9a8")
    }
}

struct HeaderArt: View {
    @Environment(\.tones) private var tones
    let name: String
    let color: String

    var body: some View {
        let shades = Shades(color, dark: tones.dark)
        Canvas { context, size in
            // Covers all of it. The rest falls off at the top and sides.
            let scale = max(size.width / 1600, size.height / 200)
            context.translateBy(x: (size.width - 1600 * scale) / 2, y: size.height - 200 * scale)
            context.scaleBy(x: scale, y: scale)
            let pen = Pen(context: context)
            pen.rect(0, 0, 1600, 200, shades.sky)
            switch name {
            case "hills": hills(pen, shades)
            case "waves": waves(pen, shades)
            case "garden": garden(pen, shades)
            case "kitchen": kitchen(pen, shades)
            case "city": city(pen, shades)
            case "paper": paper(pen, shades)
            case "stars": stars(pen, shades)
            default: confetti(pen, shades)
            }
        }
        .clipped()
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

private func hills(_ pen: Pen, _ c: Shades) {
    pen.sun(905, 62, 31, c.glow)
    pen.fill("M0 122C180 84 330 82 520 112s330 34 560-6 340-22 520 4V200H0Z", c.far)
    pen.at(704, 128) {
        $0.fill("M12 -46h8v22h-8z", c.near)
        $0.fill("M-24 -26H24V14H-24z", c.paper)
        $0.fill("M-33 -23L0 -51L33 -23z", c.near)
        $0.fill("M-16 -16h9v9h-9zM6 -16h11V14H6z", c.mid)
    }
    pen.fill("M0 160C200 128 420 122 620 134s380 40 620 14 260-22 360-12V200H0Z", c.mid)
    pen.fill("M0 184C260 158 520 166 780 180s560-6 820-16V200H0Z", c.near)
    for (x, y, size) in [(430, 172, 1), (462, 172, 0.7), (1010, 180, 0.9), (1190, 176, 1.1), (1226, 176, 0.7), (180, 176, 0.9)] as [(CGFloat, CGFloat, CGFloat)] {
        pen.at(x, y, size: size) { $0.fill("M0 -58L12 -32H7L18 4H-18L-7 -32H-12Z", c.near) }
    }
}

private func wave(_ start: Int, _ y: Int, _ half: Int, _ high: Int, _ times: Int) -> String {
    "M\(start) \(y)q\(half / 2) -\(high) \(half) 0" + String(repeating: "t\(half) 0", count: times) + "V200H\(start)Z"
}

private func waves(_ pen: Pen, _ c: Shades) {
    pen.sun(690, 104, 34, c.glow)
    pen.fill(wave(0, 118, 100, 18, 15), c.far)
    pen.at(908, 128, turn: -3) {
        $0.fill("M4 -66V-8H46ZM-4 -56V-8H-32Z", c.paper)
        $0.fill("M-44 -2H54L38 18H-28Z", c.near)
    }
    pen.fill(wave(-60, 146, 130, 22, 12), c.mid)
    pen.fill(wave(-20, 174, 160, 20, 10), c.near)
}

private let leaves: [(CGFloat, CGFloat, Int)] = [
    (150, 78, 0), (250, 108, 1), (352, 66, 2), (452, 120, 0), (560, 84, 1), (655, 62, 2), (748, 112, 1), (845, 88, 0), (945, 126, 2), (1050, 74, 1), (1148, 104, 0), (1252, 68, 2), (1350, 118, 1), (1450, 82, 0),
]

private func garden(_ pen: Pen, _ c: Shades) {
    pen.fill("M0 150C300 116 560 132 820 144s520 0 780-18V200H0Z", c.far)
    for (i, (x, height, kind)) in leaves.enumerated() {
        pen.at(x, 184) { plant in
            plant.line("M0 0V-\(height)", c.near, 4)
            plant.fill("M0 -16C-26 -16 -32 -34 -33 -44C-12 -44 0 -34 0 -16ZM0 -30C22 -30 28 -44 29 -54C10 -54 0 -46 0 -30Z", c.mid)
            plant.at(0, -height) { top in
                switch kind {
                case 0:
                    for turn in 0..<5 { top.at(0, 0, turn: Double(turn * 72)) { $0.dot(0, -12, 9.5, i % 2 == 1 ? c.paper : c.near) } }
                    top.dot(0, 0, 7.5, c.glow)
                case 1: top.fill("M-15 -22L-7 -14L0 -26L7 -14L15 -22V-4C15 6 8 11 0 11S-15 6 -15 -4Z", c.near)
                default:
                    for turn in -2...2 { top.at(0, 0, turn: Double(turn * 30)) { $0.fill("M0 0C-6 -9 -5 -18 0 -24C5 -18 6 -9 0 0Z", c.paper) } }
                    top.dot(0, 0, 6, c.near)
                }
            }
        }
    }
    pen.fill("M0 184C260 172 620 178 860 182s500 0 740-8V200H0Z", c.near)
}

private func kitchen(_ pen: Pen, _ c: Shades) {
    pen.fill("M0 0H1600V26H0Z", c.far, 0.5)
    pen.line("M250 46H640M960 46H1350", c.near, 4)
    for path in [
        "M300 46h5v44h-5zM289 88h27v30c0 9-6 14-13.500 14S289 127 289 118z", "M380 46h5v36h-5zM366 82h33l-4 42h-25z", "M462 46h5v40h-5zM464.500 84c15 0 20 13 20 26s-8 24-20 24-20-11-20-24 5-26 20-26z",
        "M1050 46h5v30h-5zM1052.500 76a28 28 0 1 1 0 56a28 28 0 1 1 0-56z", "M1130 46h5v30h-5zM1132.500 76a24 24 0 1 1 0 48a24 24 0 1 1 0-48z", "M1202 46h5v54h-5zM1196 98h17v36h-17z",
    ] { pen.fill(path, c.near) }
    pen.fill("M548 46h4v28h-4zM528 74h44v10h-44zM532 84h36l-4 40h-28zM1276 46h4v34h-4zM1258 80h40v8h-40zM1262 88h32v38h-32z", c.mid)
    pen.at(800, 184) {
        $0.fill("M-66 -64H66V-10C66 -3 61 0 54 0H-54C-61 0 -66 -3 -66 -10ZM-84 -54h18v10h-18zM66 -54h18v10H66z", c.near)
        $0.fill("M-72 -76H72V-64H-72ZM-12 -88h24v12h-24z", c.mid)
        $0.line("M-26 -98c-9-12 9-18 0-32M0 -102c-9-12 9-18 0-32M26 -98c-9-12 9-18 0-32", c.far, 4)
    }
    pen.fill("M610 150h70v28c0 4-3 6-7 6h-56c-4 0-7-2-7-6zM680 156h8c16 0 16 20 0 20h-8v-6h7c7 0 7-8 0-8h-7z", c.paper)
    pen.fill("M930 126h44v58h-44zM936 116h32v10h-32zM990 140h36v44h-36zM995 131h26v9h-26z", c.mid)
    pen.fill("M0 184H1600V200H0Z", c.near)
}

private let buildings: [(CGFloat, CGFloat, CGFloat)] = [
    (40, 90, 74), (140, 66, 112), (215, 104, 60), (330, 72, 132), (412, 92, 88), (515, 58, 118), (584, 110, 70), (704, 74, 142), (788, 96, 96), (896, 60, 126), (966, 118, 66), (1094, 70, 116), (1174, 88, 82),
    (1272, 64, 136), (1346, 102, 72), (1458, 80, 106),
]
private let farther: [(CGFloat, CGFloat, CGFloat)] = [
    (0, 120, 104), (130, 90, 138), (262, 110, 92), (390, 84, 158), (486, 130, 110), (640, 90, 150), (752, 120, 118), (880, 96, 160), (1000, 120, 100), (1130, 88, 146), (1232, 120, 112), (1366, 90, 154), (1470, 130, 96),
]

private func city(_ pen: Pen, _ c: Shades) {
    pen.sun(700, 64, 28, c.glow)
    for (x, width, height) in farther { pen.rect(x, 200 - height, width, height, c.far) }
    for (i, (x, width, height)) in buildings.enumerated() {
        let color = i % 2 == 1 ? c.mid : c.near, top = 200 - height
        pen.rect(x, top, width, height, color, corner: 2)
        if i % 4 == 1 { pen.rect(x + width / 2 - 1.5, top - 22, 3, 24, color) } else if i % 4 == 2 { pen.fill("M\(x) \(top + 1)L\(x + width / 2) \(top - 18)L\(x + width) \(top + 1)Z", color) }
        for row in 0..<Int((height - 26) / 20) {
            for column in 0..<Int((width - 14) / 20) where (i * 7 + row * 5 + column * 3) % 4 != 0 {
                let lit = (i + row * 3 + column) % 5 == 0
                pen.rect(x + 12 + CGFloat(column) * 20, top + 14 + CGFloat(row) * 20, 9, 11, lit ? c.glow : c.sky, corner: 1, lit ? 1 : 0.55)
            }
        }
    }
}

private func paper(_ pen: Pen, _ c: Shades) {
    for (x, y, turn, kind) in [(210, 168, -11, 0), (470, 178, 7, 1), (1180, 180, -8, 1), (1420, 166, 10, 0), (800, 174, -3, 2)] as [(CGFloat, CGFloat, Double, Int)] {
        pen.at(x, y, turn: turn) { sheet in
            sheet.fill("M-112 -120H118V110H-112z", c.near, 0.16)
            sheet.fill("M-116 -126H114V104H-116z", kind == 1 ? c.far : c.paper)
            if kind == 1 { return sheet.line("M-92 -88H90M-92 -62H90M-92 -36H40M-92 -10H70", c.mid, 5, 0.6) }
            for (i, end) in [74, 34, 88, 50].enumerated() {
                let top = CGFloat(-90 + i * 30)
                sheet.context.stroke(Path(roundedRect: CGRect(x: -94, y: top, width: 15, height: 15), cornerRadius: 4), with: .color(c.mid), lineWidth: 3)
                if i < (kind == 0 ? 1 : 2) { sheet.line("M-91 \(top + 8)l4 4 7-8", c.near, 3) }
                sheet.line("M-66 \(top + 8)H\(end)", c.mid, 5, 0.6)
            }
        }
    }
    pen.at(1000, 128, turn: 38) {
        $0.fill("M-9 -96H9V48H-9z", c.near)
        $0.fill("M-9 -110H9V-96H-9z", c.mid)
        $0.fill("M-9 48H9L0 76Z", c.paper)
        $0.fill("M-3.500 65H3.500L0 76Z", c.near)
    }
}

private let sky: [(CGFloat, CGFloat, CGFloat)] = [
    (90, 60, 2), (170, 128, 1.5), (255, 40, 2.5), (330, 96, 1.5), (420, 30, 2), (470, 150, 2), (560, 62, 1.5), (640, 118, 2), (700, 36, 1.5), (905, 44, 2), (950, 140, 1.5), (1090, 30, 1.5), (1135, 156, 2),
    (1240, 104, 1.5), (1310, 42, 2.5), (1390, 132, 2), (1470, 66, 1.5), (1545, 110, 2),
]
private let patterns: [[(CGFloat, CGFloat)]] = [
    [(205, 88), (268, 58), (338, 74), (396, 44), (452, 80), (398, 110), (338, 74)], [(1002, 60), (1058, 92), (1122, 78), (1176, 112), (1238, 70)],
]

private func stars(_ pen: Pen, _ c: Shades) {
    pen.rect(0, 0, 1600, 200, c.near)
    pen.fill("M0 0H1600V60C1200 130 900 20 560 96S160 120 0 70Z", c.mid, 0.4)
    pen.fill("M806 34a40 40 0 1 0 34 62a34 34 0 0 1 -34 -62z", c.glow)
    for points in patterns {
        pen.line("M" + points.map { "\($0.0) \($0.1)" }.joined(separator: "L"), c.mid, 1.5, 0.8)
        for (x, y) in points { pen.dot(x, y, 4, c.glow) }
    }
    for (x, y, radius) in sky { pen.dot(x, y, radius, c.paper, 0.75) }
    for (x, y, size) in [(560, 128, 1), (1290, 150, 0.8), (110, 150, 0.7), (1440, 38, 0.8)] as [(CGFloat, CGFloat, CGFloat)] {
        pen.at(x, y, size: size) { $0.fill("M0 -13C1.500 -3 3 -1.500 13 0C3 1.500 1.500 3 0 13C-1.500 3 -3 1.500 -13 0C-3 -1.500 -1.500 -3 0 -13Z", c.glow) }
    }
}

private func confetti(_ pen: Pen, _ c: Shades) {
    for i in 0..<76 {
        let color = [c.near, c.mid, c.far, c.paper, c.glow][(i * 3) % 5], place = Double(i)
        pen.at((place * 137.5 + 23).truncatingRemainder(dividingBy: 1600), (place * 61.8 + Double(i % 7) * 9).truncatingRemainder(dividingBy: 188), turn: (place * 47).truncatingRemainder(dividingBy: 180)) {
            switch i % 5 {
            case 0: $0.dot(0, 0, 6, color)
            case 1: $0.fill("M0 -8L8 6H-8Z", color)
            case 4: $0.line("M-16 0q5 -10 10 0t10 0 10 0", c.near, 4)
            default: $0.rect(-4.5, -9, 9, 18, color, corner: 1.5)
            }
        }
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
                // Only parts of circles are used.
                let radius = scanner.number()
                _ = (scanner.number(), scanner.number())
                let large = scanner.number() != 0, sweep = scanner.number() != 0
                next = point()
                addArc(from: at, to: next, radius: radius, large: large, sweep: sweep)
            default:
                closeSubpath()
                next = start
            }
            (at, control, before) = (next, bend, kind)
        }
    }

    private mutating func addArc(from a: CGPoint, to b: CGPoint, radius: CGFloat, large: Bool, sweep: Bool) {
        let half = hypot(b.x - a.x, b.y - a.y) / 2
        guard half > 0 else { return }
        let radius = max(radius, half), away = (radius * radius - half * half).squareRoot() * (large == sweep ? -1 : 1)
        let center = CGPoint(x: (a.x + b.x) / 2 - away * (b.y - a.y) / (2 * half), y: (a.y + b.y) / 2 + away * (b.x - a.x) / (2 * half))
        func angle(_ p: CGPoint) -> Angle { .radians(atan2(p.y - center.y, p.x - center.x)) }
        // In these coordinates, which go down, clockwise is the other way around.
        addArc(center: center, radius: radius, startAngle: angle(a), endAngle: angle(b), clockwise: !sweep)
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
