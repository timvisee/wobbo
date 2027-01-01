// The names of tasks, in which links, Markdown and other tasks work.

import SwiftUI
import WobboCore

/** Marks the part of a text that is another task, and whether that is done. */
private enum PillKey: AttributedStringKey {
    typealias Value = Bool
    static let name = "pill"
}

@available(iOS 18, *)
private struct PillMark: TextAttribute { let isDone: Bool }

/** Draws rounded backgrounds behind other tasks, which text can't do by itself. */
@available(iOS 18, *)
private struct PillRenderer: TextRenderer {
    let open: Color
    let done: Color
    let corner: CGFloat

    var displayPadding: EdgeInsets { EdgeInsets(top: 3, leading: 3, bottom: 3, trailing: 3) }

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        for line in layout {
            // A name can have several parts, and go on in the next line.
            var pill: (area: CGRect, isDone: Bool)?
            func finish() {
                if let pill { context.fill(Path(roundedRect: pill.area.insetBy(dx: 0, dy: -1), cornerRadius: min(corner, pill.area.height / 2), style: .continuous), with: .color(pill.isDone ? done : open)) }
                pill = nil
            }
            for run in line {
                guard let mark = run[PillMark.self] else { finish(); continue }
                let area = run.typographicBounds.rect
                pill = (pill?.area.union(area) ?? area, mark.isDone)
            }
            finish()
            context.draw(line)
        }
    }
}

/** Text with marks, in which other tasks are pills. */
struct MarkedText: View {
    @Environment(\.theme) private var theme
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space: Space?
    let content: String
    var isName = false

    var body: some View {
        let text = Marks(tones: tones, space: space, isName: isName).text(inlineOf(content)), parts = text.runs[PillKey.self]
        if #available(iOS 18, *), parts.contains(where: { $0.0 != nil }) {
            parts.reduce(Text(verbatim: "")) { all, part in
                let piece = Text(AttributedString(text[part.1]))
                return Text("\(all)\(part.0.map { piece.customAttribute(PillMark(isDone: $0)) } ?? piece)")
            }
            .textRenderer(PillRenderer(open: tones.accentSoft, done: tones.hover, corner: 7 * theme.round))
        } else { Text(text) }
    }
}

/** Turns what is understood of a text into what is shown. */
@MainActor struct Marks {
    let tones: Tones
    let space: Space?
    /** In a name, a task that is gone is only text. */
    var isName = false

    func text(_ parts: [Inline], _ intent: InlinePresentationIntent = []) -> AttributedString {
        var all = AttributedString()
        for part in parts { all += text(part, intent) }
        return all
    }

    private func text(_ part: Inline, _ intent: InlinePresentationIntent) -> AttributedString {
        switch part {
        case .text(let text): return plain(text, intent)
        case .code(let text):
            var code = plain(text, intent.union(.code))
            code.backgroundColor = tones.hover
            return code
        case .bold(let parts): return text(parts, intent.union(.stronglyEmphasized))
        case .italic(let parts): return text(parts, intent.union(.emphasized))
        case .struck(let parts): return text(parts, intent.union(.strikethrough))
        case .link(let url, let parts):
            let isTask = space?.taskIn(url) != nil
            if let id = space?.taskIn(url), let task = space?.state.mentioned(id) { return pill(task, url) }
            var link = parts.map { text($0, intent) } ?? plain(shortUrl(url), intent)
            if isTask, isName { return link }
            link.link = URL(string: url)
            link.underlineStyle = .single
            return link
        }
    }

    /** Another task, with the name that it has now. */
    private func pill(_ task: WobboCore.Task, _ url: String) -> AttributedString {
        var name = AttributedString(task.name.replacingOccurrences(of: "\n", with: " "))
        if task.isDone { name.strikethroughStyle = .single }
        var all = AttributedString("\u{202f}\(task.isDone ? "●" : "○")\u{a0}") + name + AttributedString("\u{202f}")
        all.foregroundColor = task.isDone ? tones.muted : Color(hex: mix(tones.palette.accent, tones.palette.text, 0.25))
        if #available(iOS 18, *) { all[PillKey.self] = task.isDone } else { all.backgroundColor = task.isDone ? tones.hover : tones.accentSoft }
        all.link = URL(string: url)
        return all
    }

    private func plain(_ text: String, _ intent: InlinePresentationIntent) -> AttributedString {
        var all = AttributedString(text)
        if !intent.isEmpty { all.inlinePresentationIntent = intent }
        return all
    }
}

struct TaskName: View {
    let content: String
    init(_ content: String) { self.content = content }

    var body: some View { if hasMarks(content) { MarkedText(content: content, isName: true) } else { Text(content) } }
}

/** Opens something, while links in it still work on their own. */
struct Tappable<Content: View>: View {
    let hasLinks: Bool
    let action: () -> Void
    @ViewBuilder let content: Content

    var body: some View {
        // A button takes every tap.
        if hasLinks { content.contentShape(Rectangle()).onTapGesture(perform: action).accessibilityElement(children: .combine).accessibilityAddTraits(.isButton).accessibilityAction(.default, action) }
        else { Button(action: action) { content.contentShape(Rectangle()) }.buttonStyle(.plain) }
    }
}

extension Space {
    /** Makes links to tasks, for what is typed. */
    var linker: @Sendable (WobboCore.Task) -> String {
        let server = account.server
        return { linkTo(server, $0) }
    }
}

/** Tasks to mention, for what is typed after `&` in a description or comment. */
struct MentionChips: View {
    @Environment(Space.self) private var space
    @Binding var text: String
    let projectId: String
    var own: String?

    var body: some View {
        if let word = mention(at: text) {
            let found = space.state.suggestTasks(String(word.dropFirst()), projectId: projectId, except: own).tasks
            Chips(all: found.map { Suggestion(label: "&\($0.typedName)", insert: $0.id, place: space.state.place(of: $0, besides: projectId)) }) { chosen in
                if let task = found.first(where: { $0.id == chosen.insert }) { text = "\(text.dropLast(word.count))\(space.link(to: task)) " }
            }
        }
    }
}

struct Chips: View {
    @Environment(\.tones) private var tones
    let all: [Suggestion]
    let pick: (Suggestion) -> Void

    var body: some View {
        if !all.isEmpty {
            ScrollView(.horizontal) {
                LazyHStack(spacing: 6) {
                    ForEach(Array(all.enumerated()), id: \.offset) { _, each in
                        Button { pick(each) } label: {
                            HStack(spacing: 6) {
                                Text(each.label).lineLimit(1).frame(maxWidth: 260)
                                if let place = each.place { Text(place).lineLimit(1).frame(maxWidth: 110).foregroundStyle(tones.muted) }
                            }
                        }
                            .type(.footnote).padding(.horizontal, 11).padding(.vertical, 7).background(tones.hover, in: .capsule).buttonStyle(.plain)
                    }
                }
            }
            .scrollIndicators(.hidden).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/** What someone folded or unfolded, which this device remembers. */
@MainActor @Observable
final class Folding {
    static let shared = Folding()
    /** Whether they are shown, for those where someone chose. */
    private var subtasks = UserDefaults.standard.dictionary(forKey: "unfolded tasks") as? [String: Bool] ?? [:]
    private var sections = UserDefaults.standard.dictionary(forKey: "unfolded sections") as? [String: Bool] ?? [:]

    /** Lists that mix projects are about what to do next, so those are short unless someone wants otherwise. */
    func shows(_ task: WobboCore.Task, _ settings: Settings, inProject: Bool) -> Bool { subtasks[task.id] ?? (settings.subtasks == "shown" || (settings.subtasks != "folded" && inProject)) }
    func shows(_ section: ProjectSection, _ settings: Settings) -> Bool { sections[section.id] ?? !settings.foldSections }

    func set(_ task: WobboCore.Task, _ shown: Bool) {
        subtasks[task.id] = shown
        UserDefaults.standard.set(subtasks, forKey: "unfolded tasks")
    }
    func set(_ section: ProjectSection, _ shown: Bool) {
        sections[section.id] = shown
        UserDefaults.standard.set(sections, forKey: "unfolded sections")
    }
    /** When something else becomes usual. */
    func forgetSubtasks() {
        subtasks = [:]
        UserDefaults.standard.removeObject(forKey: "unfolded tasks")
    }
    func forgetSections() {
        sections = [:]
        UserDefaults.standard.removeObject(forKey: "unfolded sections")
    }
}
