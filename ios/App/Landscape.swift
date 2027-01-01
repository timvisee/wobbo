// The house in the hills, at the time of the day. Drawn the same as on the website, see `Landscape.svelte`.

import SwiftUI
import WobboCore

enum Light {
    case night, dawn, day, dusk

    static func at(_ hour: Double) -> Light { hour < 6 || hour >= 21 ? .night : hour < 9 ? .dawn : hour < 17 ? .day : .dusk }

    struct Look {
        let sky, hills: [String]
        let sun, window, wall, roof, ink: String
    }
    var look: Look {
        switch self {
        case .night: Look(sky: ["#0d1730", "#22335c", "#43507d"], hills: ["#2c3a63", "#1f2c4e", "#141f3a"], sun: "#f3ecd2", window: "#ffc95c", wall: "#33436f", roof: "#0e172c", ink: "#f2f4fb")
        case .dawn: Look(sky: ["#53689f", "#d99a9d", "#fbd3a4"], hills: ["#a27f97", "#6c6386", "#3d4566"], sun: "#ffe9b8", window: "#ffd98a", wall: "#f3dfd3", roof: "#8d4350", ink: "#ffffff")
        case .day: Look(sky: ["#5fa8d6", "#a5d3e8", "#e4f1ec"], hills: ["#9cc5ae", "#5f9d80", "#2f7059"], sun: "#fff3c0", window: "#35566b", wall: "#fbf7ec", roof: "#c4573c", ink: "#0f2c3d")
        case .dusk: Look(sky: ["#2c2f66", "#a4517c", "#f39a63"], hills: ["#7d416f", "#4d3160", "#2a2146"], sun: "#ffd27a", window: "#ffd06b", wall: "#6d4672", roof: "#1f1838", ink: "#ffffff")
        }
    }
}

enum Season: Int {
    case winter, spring, summer, autumn

    /** Time zones where it is summer in January. */
    private static let south = ["Australia/", "Antarctica/", "Auckland", "Johannesburg", "Sao_Paulo", "Argentina", "Buenos_Aires", "Santiago", "Montevideo", "Asuncion", "Maputo", "Harare"]

    static func at(month: Int, zone: String = TimeZone.current.identifier) -> Season { Season(rawValue: (month + (south.contains { zone.contains($0) } ? 6 : 0)) % 12 / 3)! }

    /** Other hills, and trees that don't have their color. */
    func changes(_ light: Light) -> (hills: [String], trees: String)? {
        switch (self, light) {
        case (.winter, .night): (["#46578a", "#35446f", "#8393bd"], "#1a2747")
        case (.winter, .dawn): (["#b995a8", "#a395b5", "#dcd3e2"], "#4a4f74")
        case (.winter, .day): (["#e3eef2", "#c4dae3", "#f7fbfc"], "#2f6a5b")
        case (.winter, .dusk): (["#a7789a", "#7d6190", "#b9a6c9"], "#33285a")
        case (.spring, .day): (["#b5d79f", "#7db57a", "#3b7f5a"], "#3b7f5a")
        case (.autumn, .day): (["#e0bd78", "#c08c4c", "#7d5a35"], "#a84f2b")
        default: nil
        }
    }
}

private let trees: [(CGFloat, CGFloat, CGFloat)] = [(150, 806, 1), (212, 800, 0.68), (668, 815, 0.95), (728, 818, 0.64), (1180, 806, 0.8)]
private let stars: [(CGFloat, CGFloat, CGFloat)] = [
    (140, 90, 2), (300, 210, 1.5), (420, 70, 2.5), (560, 160, 1.5), (690, 60, 2), (830, 190, 2), (960, 90, 1.5), (1090, 230, 2.5), (220, 330, 1.5), (1010, 330, 1.5), (620, 300, 1.5), (360, 420, 2), (80, 470, 1.5), (540, 400, 2),
]

/** With the weather. On New Year's evening there are fireworks too, where there is no text in the sky. */
struct LivelyLandscape: View {
    let hour: Double
    /** As a date, such as `2026-12-31`. */
    let day: String
    var fireworks = false

    var body: some View {
        let month = Int(day.dropFirst(5).prefix(2)) ?? 1, light = Light.at(hour), isNewYear = ["12-31", "01-01"].contains(day.suffix(5)), evening = light == .dusk || light == .night
        Landscape(hour: hour, month: month).overlay { Weather(season: .at(month: month), fireworks: fireworks && isNewYear && evening) }.clipped()
    }
}

struct Landscape: View {
    let hour: Double
    let month: Int

    var body: some View {
        let light = Light.at(hour), look = light.look, season = Season.at(month: month), changes = season.changes(light), hills = (changes?.hills ?? look.hills).map(Color.init(hex:)), snow = season == .winter
        Canvas { context, size in
            let scale = max(size.width / 1600, size.height / 900), seen = size.width / scale
            context.translateBy(x: 0, y: size.height - 900 * scale)
            context.scaleBy(x: scale, y: scale)
            let pen = Pen(context: context), sky = look.sky.map(Color.init(hex:)), sun = Color(hex: look.sun)
            context.fill(
                Path(CGRect(x: 0, y: 0, width: 1600, height: 870)),
                with: .linearGradient(Gradient(stops: [.init(color: sky[0], location: 0), .init(color: sky[1], location: 0.45), .init(color: sky[2], location: 0.8)]), startPoint: .zero, endPoint: CGPoint(x: 0, y: 870))
            )
            if light == .night { for (x, y, radius) in stars { pen.dot(x, y, radius, .white, 0.8) } }
            // In the corner, so that there is room for text in the sky.
            let progress = light == .night ? (hour + 3).truncatingRemainder(dividingBy: 24) / 9 : (hour - 6) / 15
            let x = min(1000 + progress * 230, seen - 110), y = 285 - sin(progress * .pi) * 60
            pen.dot(x, y, 104, sun, 0.14)
            pen.dot(x, y, 74, sun, 0.18)
            pen.dot(x, y, 47, sun)
            pen.fill("M0 640C160 590 300 560 470 590s330 70 540 4 390-64 590 6V870H0Z", hills[0])
            pen.at(430, 664) { house in
                for (x, y, radius) in [(36, -128, 7), (45, -148, 10), (60, -172, 13)] as [(CGFloat, CGFloat, CGFloat)] { house.dot(x, y, radius, sky[2], 0.5) }
                house.fill("M28 -112h15v44H28z", Color(hex: look.roof))
                house.fill("M-50 -60H50V14H-50z", Color(hex: look.wall))
                house.fill("M-66 -54L0 -108L66 -54z", Color(hex: look.roof))
                if snow { house.fill("M-66 -54L0 -108L66 -54L52 -54L34 -62L18 -52L0 -64L-16 -54L-34 -64L-48 -54Z", .white, 0.92) }
                house.fill("M-33 -40h11v11h-11zM-20 -40h11v11h-11zM-33 -27h11v11h-11zM-20 -27h11v11h-11zM12 -40h22V14H12z", Color(hex: look.window))
            }
            pen.fill("M0 738C130 700 280 662 430 662S740 744 960 726s420-86 640-34V870H0Z", hills[1])
            // On white hills, a path of the sky's color can't be seen.
            pen.fill("M443 662C470 700 408 728 446 800H500C452 736 508 704 463 663Z", snow && light == .day ? Color(hex: "#7f9fae") : sky[2], 0.3)
            pen.fill("M0 820C220 770 420 782 640 808S1160 812 1600 758V900H0Z", hills[2])
            for (x, y, size) in trees {
                pen.at(x, y, size: size) {
                    $0.fill("M0 -138L27 -76H15L40 6H-40L-15 -76H-27Z", changes.map { Color(hex: $0.trees) } ?? hills[2])
                    if snow { $0.fill("M0 -138L19 -94L9 -100L0 -92L-9 -100L-19 -94Z", .white, 0.92) }
                }
            }
        }
        .clipped().accessibilityHidden(true)
    }
}
