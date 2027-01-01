import Foundation
import Testing
@testable import WobboCore

// The expected values are those of `color.ts` and `appearance.ts` on the website.

@Test func colorsLikeTheWebsite() {
    let cases: [(String, String, Double, Double, Double, String, String, Double, String)] = [
        ("#8a4b2a", "#fbf8f1", 0.48216, 0.09718, 46.95, "#6f2d01", "#ad7d64", 6.3448, "#8a4b2a"),
        ("#93aaff", "#0c1222", 0.7546, 0.12539, 271.6, "#6077e2", "#6678b6", 8.3843, "#93aaff"),
        ("#ffe04a", "#ffffff", 0.90727, 0.16401, 97.16, "#c1a503", "#ffea8e", 1.3114, "#86730a"),
        ("#3f83d6", "#12161a", 0.60621, 0.14424, 254.91, "#005db6", "#326098", 4.6987, "#3f83d6"),
        ("#777777", "#808080", 0.56926, 0, 89.88, "#575757", "#7a7a7a", 1.1339, "#161616"),
    ]
    for (color, other, l, c, h, darker, mixed, ratio, clear) in cases {
        let lch = toLch(color)
        #expect(abs(lch.l - l) < 0.0001 && abs(lch.c - c) < 0.0001 && (c < 0.001 || abs(lch.h - h) < 0.01))
        #expect(fromLch(lch.l * 0.8, lch.c * 1.3, lch.h) == darker)
        #expect(mix(color, other, 0.3) == mixed)
        #expect(abs(contrast(color, other) - ratio) < 0.001)
        #expect(readable(color, on: other, 4.5) == clear)
    }
}

@Test func theOtherMode() {
    let sepia = Appearance(light: ["background": "#f3e7cf", "text": "#4a3621", "accent": "#8b4a12", "tasks": "#faf1de"], dark: [:])
    #expect(colorsFor(sepia, dark: true) == ["background": "#211906", "tasks": "#362f21", "text": "#fde3ca", "accent": "#e79e6b"])
    #expect(colorsFor(presets[2].look, dark: false) == ["background": "#f3f6fd", "sidebar": "#16203a", "tasks": "#ebf1fe", "text": "#1b2440", "accent": "#3a55c4"])
    #expect(colorsFor(Appearance(light: [:], dark: ["background": "#2a1524", "accent": "#ff96c5", "text": "#f8dfec"]), dark: false) == ["background": "#feeaf7", "text": "#32202a", "accent": "#9b3c6b"])
}

@Test func everythingCanBeRead() {
    for dark in [false, true] {
        for look in [Appearance()] + presets.map(\.look) {
            for accent in accents {
                let all = palettes(look, dark: dark, accent: accent)
                for each in [all.page, all.side, all.tasks].compactMap({ $0 }) + projectColors.map({ all.page.tinted($0.name) }) {
                    #expect(contrast(each.text, each.background) >= 7 && contrast(each.muted, each.background) >= 4.4, "\(look.fields) \(dark)")
                    #expect(contrast(each.accent, each.background) >= 3 && contrast(each.onAccent, each.accent) >= 4.4, "\(look.fields) \(dark)")
                }
            }
        }
    }
}

@Test func storingLooks() throws {
    let look = Appearance(["font": "mono", "size": "normal", "style": "odd", "light": ["text": "#ABCDEF", "accent": "red", "other": "#000000"]])
    #expect(look.fields == ["font": "mono", "light": ["text": "#abcdef"]])
    #expect(Appearance(text: look.text) == look && Appearance(text: "{}") == nil && Appearance(text: "hello") == nil)
    let project = try JSONDecoder().decode(Project.self, from: Data(#"{"id":"p","name":"P","look":{"tint":"teal","header":"image","image":"i","position":30,"emoji":null}}"#.utf8))
    #expect(project.look?.tint == "teal" && project.look?.position == 30 && project.look?.hasHeader == true)
    #expect(try JSONDecoder().decode(Project.self, from: JSONEncoder().encode(project)) == project)
    #expect(project.look?.withoutImage()?.fields == ["tint": "teal", "header": nil, "image": nil, "position": nil, "emoji": nil])
}
