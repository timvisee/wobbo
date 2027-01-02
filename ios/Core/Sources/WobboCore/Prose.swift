// What people write, with links and Markdown. See `web/src/lib/prose.ts`.

import Foundation

public enum Block: Sendable, Equatable {
    case text(String), quote(String), code(String), heading(String, level: Int), rule
    /** `line` is where it is in the text. `done` is only there for checkboxes. */
    case item(String, marker: String, depth: Int, line: Int, done: Bool?)
}

public indirect enum Inline: Sendable, Equatable {
    case text(String), code(String), bold([Inline]), italic([Inline]), struck([Inline])
    /** An address that was typed as such has no parts. */
    case link(String, [Inline]?)
}

/** Made once, as that takes a while. These can be used from everywhere. */
private struct Pattern: @unchecked Sendable {
    let expression: NSRegularExpression
    init(_ pattern: String) { expression = try! NSRegularExpression(pattern: pattern) }

    func match(_ text: String) -> [String?]? { expression.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)).map { groups($0, text) } }
    func groups(_ match: NSTextCheckingResult, _ text: String) -> [String?] { (0..<match.numberOfRanges).map { Range(match.range(at: $0), in: text).map { String(text[$0]) } } }
}

private let itemLine = Pattern(#"^(\s*)([-*•]|\d{1,3}[.)])\s+(?:\[([ xX])\]\s+)?(\S.*)$"#)
private let headingLine = Pattern(#"^(#{1,6})\s+(\S.*)$"#)
private let ruleLine = Pattern(#"^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$"#)
private let quoteLine = Pattern(#"^ {0,3}> ?(.*)$"#)
private let fenceLine = Pattern(#"^ {0,3}```[^`]*$"#)

private extension String {
    var withoutEndSpace: String { String(self[..<(lastIndex { !$0.isWhitespace }.map { index(after: $0) } ?? startIndex)]) }
}

/** Titles can end with marks too. */
private func withoutEnd(_ title: String) -> String {
    let text = title.withoutEndSpace
    guard let last = text.lastIndex(where: { $0 != "#" }) else { return text }
    let bare = text[...last]
    return bare.endIndex < text.endIndex && text[last].isWhitespace ? String(bare).withoutEndSpace : text
}

/** Cuts text up in list items, headings and such, and everything between them. */
public func blocksOf(_ text: String) -> [Block] {
    var blocks: [Block] = []
    // The code that this is in, until the line that ends it.
    var code: [String]?
    for (line, content) in text.components(separatedBy: "\n").enumerated() {
        if fenceLine.match(content) != nil {
            if let inside = code { blocks.append(.code(inside.joined(separator: "\n"))) }
            code = code == nil ? [] : nil
        } else if code != nil { code!.append(content) }
        else if ruleLine.match(content) != nil { blocks.append(.rule) }
        else if let heading = headingLine.match(content) { blocks.append(.heading(withoutEnd(heading[2]!), level: heading[1]!.count)) }
        // Lines of the same kind belong together.
        else if let quote = quoteLine.match(content) {
            if case .quote(let before) = blocks.last { blocks[blocks.count - 1] = .quote("\(before)\n\(quote[1]!)") } else { blocks.append(.quote(quote[1]!)) }
        } else if let item = itemLine.match(content) {
            let depth = min(4, item[1]!.replacingOccurrences(of: "\t", with: "  ").count / 2), marker = item[2]!
            blocks.append(.item(item[4]!, marker: marker.first!.isNumber ? marker : "•", depth: depth, line: line, done: item[3].map { $0 != " " }))
        } else if case .text(let before) = blocks.last { blocks[blocks.count - 1] = .text("\(before)\n\(content)") } else { blocks.append(.text(content)) }
    }
    if let code { blocks.append(.code(code.joined(separator: "\n"))) }
    return blocks
}

// What comes first wins, and of those at the same place the one that is first in here.
// How long they can be is limited, as looking for an end that isn't there takes long.
private let inline = Pattern([
    #"\\([\\`*_~\[\]#>+.)-])"#,
    #"(?<!`)(`{1,3})(?!`)([^\n]{1,2000}?)(?<!`)\2(?!`)"#,
    #"!?\[([^\[\]\n]{1,1000})\]\((https?://(?!\))[^\s()<>]*(?:\([^\s()<>]*\)[^\s()<>]*){0,20})\)"#,
    #"(https?://[^\s<>"]*[^\s<>".,;:!?)\]'*~])"#,
    // Just a row of stars, which would take long to find an end for from every one of them.
    #"\*{4,}"#,
    #"\*\*(?!\s)([^\n]{0,1000}?[^\s])\*\*(?!\*)"#,
    #"(?<![\p{L}\p{N}_])__(?![\s_])([^\n]{0,1000}?[^\s_])__(?![\p{L}\p{N}_])"#,
    #"~~(?![\s~])([^\n]{0,1000}?[^\s~])~~(?!~)"#,
    #"(?<![\p{L}\p{N}*])\*(?![\s*])((?:[^*\n]|\*\*[^*\n]{1,1000}\*\*){0,1000}?[^\s])\*(?![\p{L}\p{N}*])"#,
    #"(?<![\p{L}\p{N}_])_(?![\s_])([^_\n]{0,1000}?[^\s_])_(?![\p{L}\p{N}_])"#,
].joined(separator: "|"))

/** What is in a piece of text, such as bold words and links. */
public func inlineOf(_ text: String, links: Bool = true) -> [Inline] {
    var parts: [Inline] = []
    func add(_ more: String) {
        if more.isEmpty { return }
        if case .text(let before) = parts.last { parts[parts.count - 1] = .text(before + more) } else { parts.append(.text(more)) }
    }
    let all = text as NSString
    var end = 0
    for match in inline.expression.matches(in: text, range: NSRange(location: 0, length: all.length)) {
        add(all.substring(with: NSRange(location: end, length: match.range.location - end)))
        end = match.range.location + match.range.length
        let found = inline.groups(match, text)
        func inside(_ group: Int) -> [Inline] { inlineOf(found[group]!, links: links) }
        if let escaped = found[1] { add(escaped) }
        else if let code = found[3] { parts.append(.code(code)) }
        // There are no links within a link.
        else if found[4] != nil || found[6] != nil, !links { add(found[0]!) }
        else if let label = found[4] { parts.append(.link(found[5]!, inlineOf(label, links: false))) }
        else if let url = found[6] { parts.append(.link(url, nil)) }
        else if let bold = [7, 8].first(where: { found[$0] != nil }) { parts.append(.bold(inside(bold))) }
        else if found[9] != nil { parts.append(.struck(inside(9))) }
        else if let italic = [10, 11].first(where: { found[$0] != nil }) { parts.append(.italic(inside(italic))) }
        else { add(found[0]!) }
    }
    add(all.substring(from: end))
    return parts
}

/** Only the words, for where there is no room for more than that. */
public func plainOf(_ text: String) -> String {
    // Most names have none of it, and some pages go through thousands of them.
    text.utf8.contains { marks.contains($0) } ? plainOf(inlineOf(text)) : text
}
private let marks = Array("\\`*_~[".utf8)

/** Whether a name looks different from how it was typed, or has something to open. */
public func hasMarks(_ text: String) -> Bool { plainOf(text) != text || hasLinks(text) }
public func hasLinks(_ text: String) -> Bool {
    func has(_ parts: [Inline]) -> Bool {
        parts.contains { part in
            switch part {
            case .link: true
            case .bold(let inside), .italic(let inside), .struck(let inside): has(inside)
            case .text, .code: false
            }
        }
    }
    return text.contains("://") && has(inlineOf(text))
}

private func plainOf(_ parts: [Inline]) -> String {
    parts.map { part in
        switch part {
        case .text(let text), .code(let text): text
        case .bold(let parts), .italic(let parts), .struck(let parts): plainOf(parts)
        case .link(let url, let parts): parts.map(plainOf) ?? url
        }
    }.joined()
}

private let box = Pattern(#"\[([ xX])\]"#)

/** Checks or unchecks the box on a line. */
public func toggleBox(_ text: String, line: Int) -> String {
    var lines = text.components(separatedBy: "\n")
    guard lines.indices.contains(line), let found = box.match(lines[line]), let place = lines[line].range(of: found[0]!) else { return text }
    lines[line].replaceSubrange(place, with: found[1] == " " ? "[x]" : "[ ]")
    return lines.joined(separator: "\n")
}

/** Long addresses are mostly noise. The start tells where it goes. */
public func shortUrl(_ url: String) -> String {
    url.count > 60 ? "\(url.replacingOccurrences(of: #"^https?://(www\.)?"#, with: "", options: .regularExpression).prefix(45))…" : url
}

private let listLine = Pattern(#"^(\s*)([-*•]|\d{1,3}[.)])(\s+)(\[[ xX]\]\s+)?(.*)$"#)

/** What Return does within a list: start the next item, or end the list on an empty one. Nothing when it isn't in a list. */
public func continueList(_ before: String) -> (remove: Int, insert: String)? {
    let line = before.components(separatedBy: "\n").last ?? ""
    guard let found = listLine.match(line) else { return nil }
    if found[5]!.allSatisfy(\.isWhitespace) { return (line.count, "") }
    let marker = found[2]!
    let next = Int(marker.dropLast()).map { "\($0 + 1)\(marker.last!)" } ?? marker
    return (0, "\n\(found[1]!)\(next)\(found[3]!)\(found[4] == nil ? "" : "[ ] ")")
}

// Names of projects and such, while typing.

private let lastWord = Pattern(#"(?:^|\s)([#@+/][^\s#@+/]*)$"#)

private let waitWords = try! NSRegularExpression(pattern: #"(?:^|\s)(?:wait|hide)\s+(?:until|till)(\s+&?[^&]{0,80})?$"#, options: .caseInsensitive)
private let taskWords = Pattern(#"(?:^|\s)(&(?:[^\s&][^&\n]{0,80})?)$"#)

/** `insert` takes the place of what was typed of it. Without that, it asks for a day. */
public struct Suggestion: Sendable, Equatable {
    public let label: String
    public let insert: String?
    /** The project, if it's another one. */
    public let place: String?
    public init(label: String, insert: String?, place: String? = nil) { (self.label, self.insert, self.place) = (label, insert, place) }
}

extension Overview {
    /** What fits the end of what is typed, such as `#gro`, and how much of the text that is. */
    public func suggestions(for text: String, _ parsed: Parsed, ignored: [Span] = [], projectId: String?, subtask: Bool, own: String? = nil, parent: String? = nil) -> (length: Int, all: [Suggestion]) {
        let place = projectId ?? data.inbox?.id ?? "", whole = text as NSString
        /** It means something already, or was there before. */
        func isSettled(_ length: Int) -> Bool {
            let start = whole.length - length, end = (text.withoutEndSpace as NSString).length
            return (parsed.matches.map(\.span) + ignored).contains { $0.end > start + 1 && $0.start < end && $0.end >= min(end, start + 2) }
        }
        if settings.uses(.waiting), let found = waitWords.firstMatch(in: text, range: NSRange(location: 0, length: whole.length)) {
            let rest = found.range(at: 1).location == NSNotFound ? "" : whole.substring(with: found.range(at: 1)), length = (rest as NSString).length
            if isSettled(length) { return (0, []) }
            let query = rest.replacingOccurrences(of: "&", with: "").trimmingCharacters(in: .whitespacesAndNewlines)
            let days = rest.contains("&") ? [] : ["Tomorrow", "Next week"].filter { query.isEmpty || fold($0).contains(fold(query)) }.map { Suggestion(label: $0, insert: " \($0.lowercased()) ") } + (query.isEmpty ? [Suggestion(label: "Pick a date…", insert: nil)] : [])
            return (length, days + suggestWaits(query, projectId: place, for: own, parent: parent).tasks.map { Suggestion(label: "&\($0.typedName)", insert: " &\($0.typedName) ", place: self.place(of: $0, besides: place)) })
        }
        if let word = mention(at: text) {
            let length = (word as NSString).length
            return (length, isSettled(length) ? [] : suggestTasks(String(word.dropFirst()), projectId: place, except: own).tasks.map { Suggestion(label: "&\($0.typedName)", insert: "&\($0.typedName) ", place: self.place(of: $0, besides: place)) })
        }
        let (word, names) = names(for: text, place, subtask)
        return ((word as NSString).length, names.map { Suggestion(label: "\(word.prefix(1))\($0)", insert: "\(word.prefix(1))\($0) ") })
    }

    private func names(for text: String, _ place: String, _ subtask: Bool) -> (word: String, names: [String]) {
        guard let word = lastWord.match(text)?[1] else { return ("", []) }
        let names: [String] = switch word.first {
        case "#": subtask ? [] : activeProjects.map(\.name)
        case "@": labels
        case "+": members(of: place).map(\.name)
        default: subtask ? [] : sections(of: place).map(\.name)
        }
        let typed = String(word.dropFirst()), query = fold(typed)
        var seen = Set<String>()
        let found = names.filter { seen.insert($0).inserted }.filter { (query.isEmpty || fold($0).contains(query)) && $0.lowercased() != typed.lowercased() }
        return (word, Array((found.filter { fold($0).hasPrefix(query) } + found.filter { !fold($0).hasPrefix(query) }).prefix(30)))
    }
}

/** What is typed of another task at the end of a text, with the `&`. */
public func mention(at text: String) -> String? { text.contains("&") ? taskWords.match(text)?[1] : nil }

/** The first line that says something, for in a list. */
public func summaryOf(_ description: String) -> String {
    // Long ones can be pages, of which this only needs the start.
    for block in blocksOf(String(description.prefix(2000))) {
        switch block {
        case .rule: continue
        case .text(let text), .quote(let text), .code(let text), .heading(let text, _), .item(let text, _, _, _, _):
            if let line = plainOf(text).split(whereSeparator: \.isNewline).first(where: { !$0.allSatisfy(\.isWhitespace) }) { return String(line) }
        }
    }
    return ""
}
