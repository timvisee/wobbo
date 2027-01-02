// The face of the app, drawn the same as on the website. See `Mascot.svelte`.

import SwiftUI
import WobboCore

enum Mood: CaseIterable {
    case hello, calm, happy, puzzled, sleepy, working
    var title: String {
        switch self {
        case .hello: "Says hello"
        case .calm: "All is well"
        case .happy: "You did it"
        case .puzzled: "Can’t find it"
        case .sleepy: "Offline"
        case .working: "Maintenance"
        }
    }
}

private let ink = Color(rgb: 0x43190F), apricot = Color(rgb: 0xFFA566), shade = Color(rgb: 0xF27650), sunny = Color(rgb: 0xFFC94D), leaf = Color(rgb: 0x4FB286), sky = Color(rgb: 0x6C8CF5)

struct Mascot: View {
    @Environment(\.accessibilityReduceMotion) private var still
    let mood: Mood
    var size: CGFloat = 112
    @State private var tilt = 0.0
    @State private var wave = 0.0

    var body: some View {
        ZStack {
            layer { $0.context.fill(Path(ellipseIn: CGRect(x: 33, y: 102, width: 54, height: 8)), with: .color(ink.opacity(0.13))) }
            ZStack {
                layer { $0.line(mood == .happy ? "M28 60Q15 53 13 38" : "M27 70Q16 74 14 84", shade, 8) }
                layer { $0.line(right, shade, 8) }.rotationEffect(.degrees(-14 * wave), anchor: UnitPoint(x: 92 / 120, y: 64 / 120))
                layer(face)
            }
            // Rocks a bit, like a toy that tips over and comes back up.
            .rotationEffect(.degrees(tilt), anchor: UnitPoint(x: 0.5, y: 104 / 120))
            layer(around)
        }
        .frame(width: size, height: size).accessibilityHidden(true)
        .task(id: mood) {
            if still || mood == .sleepy { return }
            withAnimation(.easeInOut(duration: 0.24)) { tilt = -9 }
            try? await Job.sleep(for: .milliseconds(240))
            withAnimation(.spring(response: 0.8, dampingFraction: 0.22)) { tilt = 0 }
            if mood != .hello { return }
            for _ in 0..<3 {
                withAnimation(.easeInOut(duration: 0.42)) { wave = 1 }
                try? await Job.sleep(for: .milliseconds(420))
                withAnimation(.easeInOut(duration: 0.42)) { wave = 0 }
                try? await Job.sleep(for: .milliseconds(420))
            }
        }
    }

    private func layer(_ draw: @escaping (Pen) -> Void) -> some View {
        Canvas { context, size in
            context.scaleBy(x: size.width / 120, y: size.height / 120)
            draw(Pen(context: context))
        }
    }

    private var right: String {
        switch mood {
        case .happy: "M92 60Q105 53 107 38"
        case .hello: "M92 64Q105 59 108 44"
        case .puzzled: "M92 72Q107 74 107 59"
        default: "M93 70Q104 74 106 84"
        }
    }

    private func face(_ pen: Pen) {
        pen.fill("M60 22C85 22 97 32 98 59C99 89 84 105 60 105C36 105 21 89 22 59C23 32 35 22 60 22Z", apricot)
        pen.fill("M22.3 70C25 93 39 105 60 105C81 105 95 93 97.7 70C92 88 78 96 60 96C42 96 28 88 22.3 70Z", shade, 0.55)
        for x in [35.0, 85] { pen.context.fill(Path(ellipseIn: CGRect(x: x - 5.5, y: 67.2, width: 11, height: 7.6)), with: .color(Color(rgb: 0xEE4F5E).opacity(0.26))) }
        if mood == .sleepy { return pen.line("M39 57Q45 62 51 57M69 57Q75 62 81 57M55 77Q60 80 65 77", ink, 5) }
        pen.dot(46, 56, 5.6, ink)
        if mood == .puzzled || mood == .working { pen.dot(76, 56, 5.6, ink) } else { pen.line("M64 56L69.6 61.6L81 49", ink, 6.2) }
        switch mood {
        case .puzzled:
            pen.line("M73 43Q79 38 85 42", ink, 4.5)
            pen.line("M50 79Q55 73 60 78Q65 83 70 76", ink, 5)
        case .happy:
            pen.fill("M44 71H76C76 83 69 89 60 89C51 89 44 83 44 71Z", ink)
            pen.line("M44 71H76C76 83 69 89 60 89C51 89 44 83 44 71Z", ink, 4)
            pen.line("M54 85Q60 80 66 85", apricot, 5)
        default: pen.line("M43 74C51 86 69 86 77 74", ink, 6.2)
        }
        if mood == .working {
            pen.fill("M29 37C31 19 43 12 60 12C77 12 89 19 91 37Z", sunny)
            pen.line("M23 38H97M60 13V30", Color(rgb: 0xF0A92E), 7)
        }
    }

    private func around(_ pen: Pen) {
        let gray = Color(rgb: 0x8E9BB3)
        switch mood {
        case .happy:
            pen.line("M27 17L30 22", sunny, 5)
            pen.line("M60 5V10", leaf, 5)
            pen.line("M93 17L90 22", sky, 5)
            pen.dot(8, 24, 2.5, apricot)
            pen.dot(112, 24, 2.5, apricot)
        case .sleepy:
            pen.line("M95 27H103L95 36H103", gray, 3.5)
            pen.line("M108 10H114L108 17H114", gray, 3)
        case .puzzled:
            pen.line("M101 17C101 8 114 8 114 17C114 23 108 22 108 28", gray, 4.5)
            pen.dot(108, 36, 2.25, gray)
        default: break
        }
    }
}

/** For a page with nothing on it. */
struct Nothing: View {
    let title: String
    let mood: Mood
    let text: String

    var body: some View {
        ContentUnavailableView { Label { Text(title) } icon: { Mascot(mood: mood) } } description: { Text(text) }
    }
}

// What falls from the sky in a season, and fireworks.

private struct Kind {
    let count: Int
    let sizes, speeds: ClosedRange<Double>
    let sway: Double
    let isLeaf: Bool
    let colors: [Color]

    static func of(_ season: Season) -> Kind? {
        switch season {
        case .winter: Kind(count: 90, sizes: 1.4...4, speeds: 28...75, sway: 16, isLeaf: false, colors: [.white])
        case .spring: Kind(count: 26, sizes: 3.5...6, speeds: 22...48, sway: 40, isLeaf: true, colors: [0xFFD3DE, 0xFFF0F4, 0xFFB9CC].map(Color.init(rgb:)))
        case .autumn: Kind(count: 22, sizes: 5...9, speeds: 35...70, sway: 46, isLeaf: true, colors: [0xD9652B, 0xE8A03A, 0xB8432F, 0xC98A3C].map(Color.init(rgb:)))
        case .summer: nil
        }
    }
}

/** Everything in the air. */
@MainActor private final class Sky {
    struct Bit { var x, y, at: Double; let size, speed: Double; let color: Color }
    struct Spark { var x, y, side, down: Double }
    struct Rocket { let x: Double; var y: Double; let top: Double; let color: Color; var age = 0.0; var sparks: [Spark]? }
    private static let burst = 1.7
    private let kind: Kind?
    private let fireworks: Bool
    private var bits: [Bit] = []
    private var rockets: [Rocket] = []
    private var next = 0.3
    private var size = CGSize.zero
    private var last: Date?

    init(_ kind: Kind?, fireworks: Bool) { (self.kind, self.fireworks) = (kind, fireworks) }

    func move(to date: Date, in size: CGSize) {
        if size != self.size {
            self.size = size
            if let kind {
                let count = Int(Double(kind.count) * min(1.4, max(0.25, (size.width * size.height / 960_000).squareRoot())))
                bits = (0..<count).map { _ in Bit(x: .random(in: 0...1) * size.width, y: .random(in: 0...1) * size.height, at: .random(in: 0...7), size: .random(in: kind.sizes), speed: .random(in: kind.speeds), color: kind.colors.randomElement()!) }
            }
        }
        // Not a jump after the app was away.
        let step = min(0.04, date.timeIntervalSince(last ?? date))
        last = date
        for i in bits.indices {
            bits[i].at += step
            bits[i].y += bits[i].speed * step
            if bits[i].y > size.height + 10 { (bits[i].x, bits[i].y) = (.random(in: 0...1) * size.width, -10) }
        }
        if !fireworks { return }
        next -= step
        if next <= 0 {
            next = .random(in: 0.5...1.4)
            rockets.append(Rocket(x: .random(in: 0.05...0.95) * size.width, y: size.height * 0.7, top: .random(in: 0.15...0.4) * size.height, color: [sunny, apricot, Color(rgb: 0x8FD8B8), Color(rgb: 0x9DB4FF), Color(rgb: 0xE3B3FF), .white].randomElement()!))
        }
        for i in rockets.indices {
            rockets[i].age += step
            if rockets[i].sparks == nil {
                rockets[i].y -= (rockets[i].y - rockets[i].top + 60) * 2.4 * step
                if rockets[i].y > rockets[i].top { continue }
                let speed = Double.random(in: 110...190), rocket = rockets[i]
                rockets[i].age = 0
                rockets[i].sparks = (0..<36).map { n in
                    let angle = Double(n) / 36 * 2 * .pi, fast = n % 2 == 1 ? speed : speed * 0.55
                    return Spark(x: rocket.x, y: rocket.y, side: cos(angle) * fast, down: sin(angle) * fast)
                }
            } else {
                let drag = exp(-1.7 * step)
                for n in rockets[i].sparks!.indices {
                    rockets[i].sparks![n].side *= drag
                    rockets[i].sparks![n].down = rockets[i].sparks![n].down * drag + 55 * step
                    rockets[i].sparks![n].x += rockets[i].sparks![n].side * step
                    rockets[i].sparks![n].y += rockets[i].sparks![n].down * step
                }
            }
        }
        rockets.removeAll { $0.sparks != nil && $0.age > Self.burst }
    }

    func draw(_ context: GraphicsContext) {
        for bit in bits {
            let x = bit.x + sin(bit.at * 1.1) * (kind?.sway ?? 0)
            if kind?.isLeaf != true { context.fill(Path(ellipseIn: CGRect(x: x - bit.size, y: bit.y - bit.size, width: bit.size * 2, height: bit.size * 2)), with: .color(bit.color.opacity(0.85))) } else {
                var turned = context
                turned.translateBy(x: x, y: bit.y)
                turned.rotate(by: .degrees(sin(bit.at) * 86))
                let height = bit.size * (0.25 + 0.3 * abs(sin(bit.at * 1.7)))
                turned.fill(Path(ellipseIn: CGRect(x: -bit.size, y: -height, width: bit.size * 2, height: height * 2)), with: .color(bit.color.opacity(0.95)))
            }
        }
        func line(_ from: CGPoint, _ to: CGPoint, _ color: Color, _ width: Double) { context.stroke(Path { $0.move(to: from); $0.addLine(to: to) }, with: .color(color), style: StrokeStyle(lineWidth: width, lineCap: .round)) }
        for rocket in rockets {
            guard let sparks = rocket.sparks else {
                line(CGPoint(x: rocket.x, y: rocket.y), CGPoint(x: rocket.x, y: rocket.y + 12), rocket.color.opacity(0.9), 2.5)
                continue
            }
            let left = max(0, 1 - rocket.age / Self.burst)
            for spark in sparks { line(CGPoint(x: spark.x - spark.side * 0.1, y: spark.y - spark.down * 0.1), CGPoint(x: spark.x, y: spark.y), rocket.color.opacity(min(1, left * 1.8)), 1.5 + 2 * left) }
        }
    }
}

struct Weather: View {
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var sky: Sky
    private let isEmpty: Bool

    init(season: Season, fireworks: Bool) {
        let kind = Kind.of(season)
        isEmpty = kind == nil && !fireworks
        _sky = State(initialValue: Sky(kind, fireworks: fireworks))
    }

    var body: some View {
        if !isEmpty {
            TimelineView(.animation(minimumInterval: 1 / 30, paused: still)) { time in
                Canvas { context, size in
                    MainActor.assumeIsolated {
                        sky.move(to: time.date, in: size)
                        sky.draw(context)
                    }
                }
            }
            .allowsHitTesting(false).accessibilityHidden(true)
        }
    }
}
