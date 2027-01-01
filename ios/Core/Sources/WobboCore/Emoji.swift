// Finds emoji by their name. See `web/src/lib/emoji.ts`.

import Foundation

public struct Emoji: Sendable, Equatable {
    public let emoji, name: String
    /** Everything to find it by. */
    let words: [String]
}

public struct EmojiGroup: Sendable {
    public let name: String
    public var emoji: [Emoji]
    public init(name: String, emoji: [Emoji]) { (self.name, self.emoji) = (name, emoji) }
}

private func partsOf(_ text: String) -> [String] { fold(text).split { !$0.isLetter && !$0.isNumber }.map(String.init) }

/** Reads `web/src/emoji/emoji.txt`. Leaves out recent ones that can't be shown here. */
public func readEmoji(_ data: String, canShow: (String) -> Bool) -> [EmojiGroup] {
    var groups: [EmojiGroup] = []
    for line in data.split(separator: "\n") {
        if line.hasPrefix("# ") { groups.append(EmojiGroup(name: String(line.dropFirst(2)), emoji: [])) } else if let space = line.firstIndex(of: " "), !groups.isEmpty {
            let isNew = line.hasPrefix("+"), emoji = String(line[..<space].dropFirst(isNew ? 1 : 0)), about = line[line.index(after: space)...]
            if isNew, !canShow(emoji) { continue }
            groups[groups.count - 1].emoji.append(Emoji(emoji: emoji, name: String(about.prefix { $0 != "|" }), words: partsOf(String(about))))
        }
    }
    return groups
}

/** Those with every word, by name first. Also finds one that is typed or pasted. */
public func searchEmoji(_ groups: [EmojiGroup], _ text: String) -> [Emoji] {
    let all = groups.flatMap(\.emoji)
    if let typed = lastEmoji(text) { return [all.first { $0.emoji == typed } ?? Emoji(emoji: typed, name: "This one", words: [])] }
    let wanted = partsOf(text)
    func rank(_ each: Emoji) -> Int {
        let name = fold(each.name), parts = partsOf(each.name)
        return name == wanted.joined(separator: " ") ? 0 : wanted.allSatisfy(parts.contains) ? 1 : wanted.allSatisfy { name.contains($0) } ? 2 : 3
    }
    let found = all.filter { each in wanted.allSatisfy { part in each.words.contains { $0.hasPrefix(part) } } }.map { ($0, rank($0)) }
    return (0...3).flatMap { level in found.filter { $0.1 == level }.map(\.0) }
}

/** The last one in a text, however long it is. */
func lastEmoji(_ text: String) -> String? {
    text.trimmingCharacters(in: .whitespacesAndNewlines).last.flatMap { $0.unicodeScalars.contains { (0x2190...0x2BFF).contains($0.value) || (0x1F000...0x1FAFF).contains($0.value) } ? String($0) : nil }
}
