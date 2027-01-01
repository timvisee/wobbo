// What people write, and who wrote it.

import SwiftUI
import WobboCore

/** Text with links and Markdown. `onToggle` gets the line of a checkbox. */
struct Prose: View {
    @Environment(\.tones) private var tones
    let text: String
    var onToggle: ((Int) -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: 5) { ForEach(Array(blocksOf(text).enumerated()), id: \.offset) { view($1) } }.frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private func view(_ block: Block) -> some View {
        switch block {
        case .text(let text): marked(text)
        case .heading(let text, let level): marked(text).type(level == 1 ? .title2 : level == 2 ? .title3 : .headline, .bold).padding(.top, 4).accessibilityAddTraits(.isHeader)
        case .quote(let text):
            marked(text).foregroundStyle(tones.muted).padding(.leading, 13).overlay(alignment: .leading) { Capsule().fill(tones.line).frame(width: 3) }.padding(.vertical, 2)
        case .code(let text):
            ScrollView(.horizontal) { Text(text).font(.footnote.monospaced()).padding(11) }.scrollIndicators(.hidden).background(tones.hover, in: .rect(cornerRadius: 9))
        case .rule: Rectangle().fill(tones.line).frame(height: 1).padding(.vertical, 6)
        case .item(let text, let marker, let depth, let line, let done):
            HStack(alignment: .firstTextBaseline, spacing: 9) {
                if let done {
                    let box = Image(systemName: done ? "checkmark.square.fill" : "square").foregroundStyle(done ? tones.accent : tones.muted)
                    if let onToggle { Button { onToggle(line) } label: { box.padding(4).contentShape(Rectangle()) }.buttonStyle(.plain).padding(-4).accessibilityLabel("\(done ? "Uncheck" : "Check") \(plainOf(text))") }
                    else { box.accessibilityLabel(done ? "Done" : "Not done") }
                } else { Text(marker).foregroundStyle(tones.muted) }
                marked(text).strikethrough(done == true).foregroundStyle(done == true ? tones.muted : tones.text)
            }
            .padding(.leading, CGFloat(depth) * 18)
        }
    }

    private func marked(_ text: String) -> Text { Text(attributed(inlineOf(text))) }

    private func attributed(_ parts: [Inline], _ intent: InlinePresentationIntent = []) -> AttributedString {
        parts.reduce(into: AttributedString()) { all, part in
            switch part {
            case .text(let text): all += plain(text, intent)
            case .code(let text):
                var code = plain(text, intent.union(.code))
                code.backgroundColor = tones.hover
                all += code
            case .bold(let parts): all += attributed(parts, intent.union(.stronglyEmphasized))
            case .italic(let parts): all += attributed(parts, intent.union(.emphasized))
            case .struck(let parts): all += attributed(parts, intent.union(.strikethrough))
            case .link(let url, let parts):
                var link = parts.map { attributed($0, intent) } ?? plain(shortUrl(url), intent)
                link.link = URL(string: url)
                link.underlineStyle = .single
                all += link
            }
        }
    }

    private func plain(_ text: String, _ intent: InlinePresentationIntent) -> AttributedString {
        var all = AttributedString(text)
        if !intent.isEmpty { all.inlinePresentationIntent = intent }
        return all
    }
}

/** Return starts the next item in a list, or ends the list on an empty one. */
private struct ContinuesLists: ViewModifier {
    @Binding var text: String

    func body(content: Content) -> some View {
        content.onChange(of: text) { before, after in
            guard after.count == before.count + 1, after.contains("\n") else { return }
            // Where they differ is what was typed.
            let start = zip(before, after).prefix { $0 == $1 }.count, place = after.index(after.startIndex, offsetBy: start)
            // The end is the only place where the cursor ends up well.
            guard place < after.endIndex, after[place] == "\n", after.index(after: place) == after.endIndex, let next = continueList(before) else { return }
            text = String(before.dropLast(next.remove)) + next.insert
        }
    }
}
extension View {
    func continuesLists(_ text: Binding<String>) -> some View { modifier(ContinuesLists(text: text)) }
}

/** The initials of someone, in their color. */
struct Avatar: View {
    @Environment(Space.self) private var space
    let id: String?
    let name: String
    var size: CGFloat = 28

    private static let shades = projectColors.map { Color(hex: readable("#" + String(format: "%06x", $0.value), on: "#ffffff", 4.5)) }

    var body: some View {
        let words = name.split(whereSeparator: \.isWhitespace)
        Text([words.first, words.count > 1 ? words.last : nil].compactMap { $0?.first.map(String.init) }.joined().uppercased())
            .font(.system(size: size * 0.42, weight: .bold)).foregroundStyle(.white).frame(width: size, height: size)
            .background(Self.shades[space.state.personColor(id ?? "0") % Self.shades.count], in: .circle).accessibilityElement().accessibilityLabel(name)
    }
}

struct CommentRow: View {
    @Environment(Space.self) private var space
    let comment: Comment

    var body: some View {
        HStack(alignment: .top, spacing: 11) {
            Avatar(id: comment.userId, name: comment.userName ?? "Former user")
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text(comment.userName ?? "Former user").type(.subheadline, .bold).lineLimit(1)
                    Ago(at: comment.createdAt)
                }
                Prose(text: comment.content).textSelection(.enabled)
            }
        }
    }
}

/** How long ago something was. Keeps up with the time. */
struct Ago: View {
    @Environment(Space.self) private var space
    let at: Int64
    var body: some View { TimelineView(.everyMinute) { Text(ago(at, now: max(at, Int64($0.date.timeIntervalSince1970 * 1000)), today: space.state.today)).type(.caption).foregroundStyle(.secondary) } }
}

/** To change a longer text. */
struct TextSheet: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    @State var text: String
    let save: (String) -> Void
    @FocusState private var typing: Bool

    init(title: String, text: String, save: @escaping (String) -> Void) {
        self.title = title
        _text = State(initialValue: text)
        self.save = save
    }

    var body: some View {
        let clean = text.trimmingCharacters(in: .whitespacesAndNewlines)
        NavigationStack {
            PageForm { TextField("Text", text: $text, axis: .vertical).lineLimit(4...).focused($typing).continuesLists($text) }
                .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
                .onAppear { typing = true }
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Save") {
                            save(clean)
                            dismiss()
                        }
                        .disabled(clean.isEmpty)
                    }
                }
        }
        .presentationDetents([.medium, .large])
    }
}
