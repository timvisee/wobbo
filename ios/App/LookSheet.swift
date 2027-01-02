// How a project looks for everyone in it, and the app for yourself.

import PhotosUI
import SwiftUI
import WobboCore

private let maxSide: CGFloat = 1600
private let maxBytes = 600_000

/** Make a picture small enough to send. */
private func shrink(_ data: Data) -> Data? {
    guard let image = UIImage(data: data), image.size.width > 0 else { return nil }
    let scale = min(1, maxSide / max(image.size.width, image.size.height)), size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    // Drawing it also turns it the right way up.
    let small = UIGraphicsImageRenderer(size: size, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: size)) }
    return [0.82, 0.7, 0.55, 0.4, 0.25].lazy.compactMap { small.jpegData(compressionQuality: $0) }.first { $0.count <= maxBytes }
}

struct LookSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    private let given: Project
    @State private var look = Look()
    /** As it was when this opened, for who sees it. */
    @State private var opened: (me: Look?, all: Look?)
    @State private var picked: PhotosPickerItem?
    @State private var picture: Data?
    /** The one that `picture` is of. */
    @State private var pickedId: String?
    @State private var onlyMe = false
    @State private var problem = ""
    @State private var browsing = false
    @State private var findingEmoji = false

    init(project: Project) { given = project }

    /** As it is now, as what opened this may still have an older one. */
    private var project: Project { space.state.project(given.id) ?? given }

    /** A few, and the one that is chosen. */
    private var offered: [Header] { ((look.header.map { someHeaders.contains($0) ? [] : [$0] } ?? []) + someHeaders).compactMap { headers[$0] } }

    var body: some View {
        let chosen = look.image == pickedId ? picture.flatMap(UIImage.init) : nil, tones = theme.page.tinted(look.tint)
        NavigationStack {
            PageForm {
                Section {
                    VStack(alignment: .leading, spacing: 0) {
                        if look.hasHeader { LookHeader(look: look, project: project, chosen: chosen).frame(height: 84) }
                        VStack(alignment: .leading, spacing: 9) {
                            Text("\(look.emoji.map { "\($0) " } ?? "")\(project.name)").type(.title3, .bold)
                            ForEach(["Something to do", "Something else"], id: \.self) { Label($0, systemImage: "circle").foregroundStyle(tones.text, tones.muted) }
                        }
                        .padding(14)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).background(tones.background).listRowInsets(EdgeInsets())
                }
                Section("Header") {
                    ScrollView(.horizontal) {
                        HStack(spacing: 8) {
                            tile("None", look.header == nil) { look.header = nil } content: { Text("None").type(.footnote).foregroundStyle(.secondary) }
                            if space.state.user?.demoUntil == nil { PhotosPicker(selection: $picked, matching: .images) { [hover = theme.page.hover] in Image(systemName: "photo.badge.plus").frame(width: 92, height: 54).background(hover, in: .rect(cornerRadius: 10)) }.accessibilityLabel("Choose a picture") }
                            if look.image != nil { tile("Your picture", look.header == "image") { look.header = "image" } content: { LookHeader(look: image, project: project, chosen: chosen) } }
                            Button { browsing = true } label: { Label("More", systemImage: "plus").type(.footnote).foregroundStyle(theme.page.muted).frame(width: 92, height: 54).background(theme.page.hover, in: .rect(cornerRadius: 10)) }.buttonStyle(.plain).accessibilityLabel("More headers")
                            ForEach(offered) { each in tile(each.title, look.header == each.name) { look.header = each.name } content: { HeaderArt(name: each.name, color: projectColorHex(look.tint ?? project.color)) } }
                        }
                        .padding(2)
                    }
                    .scrollIndicators(.hidden)
                    if !problem.isEmpty { Text(problem).foregroundStyle(theme.page.danger) }
                    if look.header == "image" {
                        LabeledContent("Part to show") { Slider(value: Binding(get: { Double(look.position ?? 50) }, set: { look.position = Int($0) }), in: 0...100).accessibilityLabel("Which part to show") }
                    }
                }
                Section("Background") { ColorGrid(color: look.tint, hasNone: true) { look.tint = $0 } }
                Section("Emoji") {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 42))], spacing: 4) {
                        ForEach([""] + lookEmoji + (look.emoji.map { lookEmoji.contains($0) ? [] : [$0] } ?? []), id: \.self) { emoji in
                            let isChosen = (look.emoji ?? "") == emoji
                            Button { look.emoji = emoji.isEmpty ? nil : emoji } label: {
                                Group { if emoji.isEmpty { Circle().fill(Color(rgb: projectColor(project.color))).frame(width: 11, height: 11) } else { Text(emoji).font(.title3) } }
                                    .frame(width: 42, height: 42).background(isChosen ? theme.page.accentSoft : .clear, in: .rect(cornerRadius: 10))
                            }
                            .buttonStyle(.plain).accessibilityLabel(emoji.isEmpty ? "No emoji" : emoji).accessibilityAddTraits(isChosen ? .isSelected : [])
                        }
                        Button { findingEmoji = true } label: { Image(systemName: "plus").foregroundStyle(theme.page.muted).frame(width: 42, height: 42).overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(theme.page.line, lineWidth: 1) } }
                            .buttonStyle(.plain).accessibilityLabel("All emoji")
                    }
                }
                if !look.isPlain { Button("Back to plain") { (look.tint, look.header, look.emoji) = (nil, nil, nil) } }
                if isTogether {
                    Section {
                        if isAllowed {
                            Picker("Show this to", selection: Binding(get: { onlyMe }, set: { value in
                                // What they changed already is for whom they choose now.
                                if cleaned == before { look = (value ? opened.me : opened.all) ?? Look() }
                                onlyMe = value
                            })) {
                                Text("Everyone").tag(false)
                                Text("Only me").tag(true)
                            }
                        }
                        if onlyMe, cleaned != project.lookForAll { Button("Use the same as others") { look = project.lookForAll ?? Look() } }
                    } footer: { Footnote(onlyMe ? "Only you see this look." : "Everyone in this project sees this, except those who chose their own.") }
                }
            }
            .navigationTitle("Look").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Save", action: save) }
            }
        }
        .sheet(isPresented: $browsing) { HeaderPicker(chosen: look.header, color: projectColorHex(look.tint ?? project.color)) { look.header = $0 } }
        .sheet(isPresented: $findingEmoji) { EmojiPicker(chosen: look.emoji) { look.emoji = $0 } }
        .onAppear {
            onlyMe = isTogether && (!isAllowed || project.ownLook)
            opened = (project.look, project.lookForAll)
            look = current ?? Look()
        }
        .onChange(of: picked) { _, item in
            guard let item else { return }
            Job {
                let data = try? await item.loadTransferable(type: Data.self)
                guard let small = await Job.detached(operation: { data.flatMap(shrink) }).value else { return problem = "That picture can’t be used. Try another one." }
                problem = ""
                (picture, pickedId) = (small, newId())
                (look.header, look.image, look.position) = ("image", pickedId, 50)
            }
        }
    }

    private var isTogether: Bool { !project.isInbox && space.state.isShared(project.id) }
    /** Whether they can change it for everyone. */
    private var isAllowed: Bool { project.ownerId == space.state.me || project.membersEdit }
    private var before: Look? { onlyMe ? opened.me : opened.all }
    private var current: Look? { onlyMe ? project.look : project.lookForAll }
    /** Without what doesn't matter. */
    private var cleaned: Look? {
        var chosen = look
        if look.header == "image", look.image != nil { chosen.position = look.position ?? 50 } else { (chosen.image, chosen.position) = (nil, 0) }
        return look.isPlain ? nil : chosen
    }

    private var image: Look {
        var look = look
        look.header = "image"
        return look
    }

    private func tile(_ name: String, _ chosen: Bool, _ choose: @escaping () -> Void, @ViewBuilder content: () -> some View) -> some View {
        let shape = RoundedRectangle(cornerRadius: 10)
        return Button(action: choose) {
            content().frame(width: 92, height: 54).background(theme.page.hover).clipShape(shape).overlay { shape.strokeBorder(chosen ? theme.page.accent : theme.page.line, lineWidth: chosen ? 2.5 : 1) }
        }
        .buttonStyle(.plain).accessibilityLabel(name).accessibilityAddTraits(chosen ? .isSelected : [])
    }

    private func save() {
        let next = mergeLook(before, cleaned, current)
        if next != current || (!onlyMe && project.ownLook) { space.setLook(project, next, onlyMe: onlyMe, picture: next?.image != nil && next?.image == pickedId ? picture : nil) }
        dismiss()
    }
}

/** Reading them takes a moment, and so does finding out which ones this device can show. */
@MainActor private var allEmoji: [EmojiGroup]?

private func loadEmoji() -> [EmojiGroup] {
    guard let url = Bundle.main.url(forResource: "emoji", withExtension: "txt"), let data = try? String(contentsOf: url, encoding: .utf8) else { return [] }
    let font = CTFontCreateWithName("AppleColorEmoji" as CFString, 20, nil)
    return readEmoji(data) { emoji in
        // One that is too new is shown with another font, or as the parts that it's made of.
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: emoji, attributes: [.font: font]))
        guard CTLineGetGlyphCount(line) == 1, let run = (CTLineGetGlyphRuns(line) as? [CTRun])?.first else { return false }
        let used = (CTRunGetAttributes(run) as NSDictionary)[kCTFontAttributeName].map { CTFontCopyPostScriptName($0 as! CTFont) as String }
        return used?.contains("AppleColorEmoji") == true
    }
}

/** Any emoji, to look through or find by name. */
private struct EmojiPicker: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.tones) private var tones
    let chosen: String?
    let pick: (String) -> Void
    @State private var text = ""
    @State private var groups = allEmoji

    var body: some View {
        let isSearching = !text.trimmed.isEmpty, found = isSearching ? searchEmoji(groups ?? [], text) : []
        let shown = isSearching ? (found.isEmpty ? [] : [EmojiGroup(name: "Found", emoji: found)]) : groups ?? []
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 44), spacing: 4)], alignment: .leading, spacing: 4) {
                    ForEach(shown, id: \.name) { group in
                        Section {
                            ForEach(group.emoji, id: \.emoji) { each in
                                Button { choose(each.emoji) } label: { Text(each.emoji).font(.title).frame(maxWidth: .infinity, minHeight: 46).background(each.emoji == chosen ? tones.accentSoft : .clear, in: .rect(cornerRadius: 10)).contentShape(Rectangle()) }
                                    .buttonStyle(.plain).accessibilityLabel(each.name).accessibilityAddTraits(each.emoji == chosen ? .isSelected : [])
                            }
                        } header: { Heading(group.name).padding(.top, 6) }
                    }
                }
                .padding(.horizontal)
                if groups == nil { ProgressView().padding() } else if shown.isEmpty { Footnote("Nothing found. Try another word, or type an emoji with your keyboard.").padding() }
            }
            .surface(tones)
            .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: "Find an emoji").autocorrectionDisabled()
            .onSubmit(of: .search) { if let first = found.first { choose(first.emoji) } }
            .navigationTitle("Emoji").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .task {
            if groups != nil { return }
            let all = await Job.detached(operation: loadEmoji).value
            (allEmoji, groups) = (all, all)
        }
    }

    private func choose(_ emoji: String) {
        pick(emoji)
        dismiss()
    }
}

/** All drawings, by what they are about. */
private struct HeaderPicker: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.tones) private var tones
    let chosen: String?
    let color: String
    let pick: (String) -> Void
    @State private var text = ""

    var body: some View {
        let found = allHeaders.filter { $0.fits(text) }
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible())], alignment: .leading, spacing: 10) {
                    ForEach(["Places", "Themes", "Patterns"], id: \.self) { group in
                        let inside = found.filter { $0.group == group }
                        if !inside.isEmpty { Section { ForEach(inside) { tile($0) } } header: { Heading(group).padding(.top, 6) } }
                    }
                }
                .padding(.horizontal)
                if found.isEmpty { Footnote("Nothing found. You can also choose a picture of your own.").padding() }
            }
            .surface(tones)
            .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: "Find a header, such as “garden”").autocorrectionDisabled()
            .navigationTitle("Headers").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
    }

    private func tile(_ header: Header) -> some View {
        let isChosen = header.name == chosen, shape = RoundedRectangle(cornerRadius: 10)
        return Button {
            pick(header.name)
            dismiss()
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HeaderArt(name: header.name, color: color).frame(height: 62).clipShape(shape).overlay { shape.strokeBorder(isChosen ? tones.accent : tones.line, lineWidth: isChosen ? 2.5 : 1) }
                Footnote(header.title)
            }
        }
        .buttonStyle(.plain).accessibilityLabel(header.title).accessibilityAddTraits(isChosen ? .isSelected : [])
    }
}

/** One of the colors for projects. */
struct ColorGrid: View {
    let color: String?
    var hasNone = false
    let pick: (String?) -> Void

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 44))], spacing: 10) {
            if hasNone {
                Button { pick(nil) } label: { Image(systemName: color == nil ? "checkmark.circle" : "circle.slash").font(.title).frame(width: 36, height: 36) }
                    .buttonStyle(.plain).accessibilityLabel("None").accessibilityAddTraits(color == nil ? .isSelected : [])
            }
            ForEach(projectColors, id: \.name) { each in
                Button { pick(each.name) } label: {
                    Circle().fill(Color(rgb: each.value)).frame(width: 34, height: 34).overlay { if color == each.name { Image(systemName: "checkmark").foregroundStyle(.white).bold() } }
                }
                .buttonStyle(.plain).accessibilityLabel(each.name.capitalized).accessibilityAddTraits(color == each.name ? .isSelected : [])
            }
        }
        .padding(.vertical, 4)
    }
}

struct AppearanceSettings: View {
    @Environment(Space.self) private var space
    @Environment(\.theme) private var theme
    @Environment(\.colorScheme) private var scheme
    @AppStorage("theme") private var mode = "system"
    @State private var history: [Appearance] = []
    /** Being chosen, which is only saved once that stops for a moment. */
    @State private var choosing: [String: String] = [:]
    @State private var pasting = false
    @State private var pasted = ""
    @State private var copied = 0
    @State private var isCopied = false
    @Environment(\.verticalSizeClass) private var room
    /** What the system or someone asks for, as this page can be dark in light mode. */
    @Environment(\.isNight) private var dark

    private var look: Appearance { space.state.settings.look }

    var body: some View {
        let look = look, accent = space.state.accent, isPinned = room != .compact
        PageForm {
            if !isPinned { Section { LookPreview(look: withChosen, dark: dark, accent: accent).listRowInsets(EdgeInsets()) } }
            Section {
                Picker("Theme", selection: $mode) {
                    Text("Automatic").tag("system")
                    Text("Light").tag("light")
                    Text("Dark").tag("dark")
                }
                .pickerStyle(.segmented)
            } header: { Text("Theme") } footer: { Footnote("Only on this device. The rest is the same on all of your devices.") }
            Section("Color") {
                HStack(spacing: 12) {
                    ForEach(accents, id: \.self) { name in
                        Button { space.updateSettings(["accent": .string(name)]) } label: {
                            let color = WobboCore.accentColor(name, dark: dark)
                            Circle().fill(Color(hex: color)).frame(width: 36, height: 36).overlay { if accent == name { Image(systemName: "checkmark").bold().foregroundStyle(Color(hex: onAccent(color))) } }
                        }
                        .buttonStyle(.plain).accessibilityLabel(name.capitalized).accessibilityAddTraits(accent == name ? .isSelected : [])
                    }
                }
                .padding(.vertical, 4)
            }
            Section("Ready-made looks") {
                ScrollView(.horizontal) {
                    HStack(spacing: 9) {
                        ForEach(presets, id: \.name) { preset in
                            let page = Tones(palette: palettes(preset.look, dark: dark, accent: accent).page), isChosen = preset.look == look, shape = RoundedRectangle(cornerRadius: 10)
                            Button { save(preset.look) } label: {
                                HStack(spacing: 8) {
                                    Circle().fill(page.accent).frame(width: 13, height: 13)
                                    Text(preset.name).font(fontNamed(preset.look.font, size: 16) ?? .callout).foregroundStyle(page.text)
                                }
                                .padding(13).background(page.background, in: shape).overlay { shape.strokeBorder(isChosen ? theme.page.accent : theme.page.line, lineWidth: isChosen ? 2.5 : 1) }
                            }
                            .buttonStyle(.plain).accessibilityAddTraits(isChosen ? .isSelected : [])
                        }
                    }
                    .padding(2)
                }
                .scrollIndicators(.hidden)
            }
            Section {
                ForEach(colorNames, id: \.key) { each in color(each.key, each.title) }
            } header: { Text("Your own colors") } footer: { Footnote("For \(dark ? "dark" : "light") mode. The other mode follows these, unless you choose its own.") }
            Section {
                ScrollView(.horizontal) {
                    HStack(spacing: 9) { ForEach([(name: "Normal", signals: [:])] + signalSets, id: \.name) { signalSet($0.name, $0.signals) } }.padding(2)
                }
                .scrollIndicators(.hidden)
                ForEach(Array(signalNames.enumerated()), id: \.element.key) { signal($0, $1.key, $1.title) }
            } header: { Text("Priorities and dates") } footer: { Footnote("The same in light and dark mode, in a shade that is easy to read.") }
            Section("Text") {
                Picker("Font", selection: choice(\.font, usual: "system")) { ForEach(fonts, id: \.name) { Text($0.title).font(fontNamed($0.name, size: 17) ?? .body).tag($0.name) } }.pickerStyle(.navigationLink)
                Picker("Text size", selection: choice(\.size, usual: "normal")) { ForEach(sizes, id: \.self) { Text($0.capitalized) } }
            }
            Section("Lists") {
                options("Tasks", \.style, [("lines", "Lines"), ("plain", "Plain"), ("cards", "Cards")], usual: "lines")
                options("Spacing", \.density, [("compact", "Compact"), ("normal", "Normal"), ("roomy", "Roomy")], usual: "normal")
                options("Corners", \.corners, [("square", "Square"), ("normal", "Normal"), ("round", "Round")], usual: "normal")
            }
            Section {
                Toggle("Show the looks of projects", isOn: Binding(get: { space.state.settings.looks }, set: { space.updateSettings(["looks": .bool($0)]) }))
            }
            Section {
                Button(isCopied ? "Copied" : "Copy this look", systemImage: isCopied ? "checkmark" : "doc.on.doc") {
                    UIPasteboard.general.string = withChosen.text
                    copied += 1
                }
                .disabled(withChosen == Appearance()).sensoryFeedback(.success, trigger: copied)
                Button("Paste a look", systemImage: "doc.on.clipboard") { pasting = true }
                Button("Undo", systemImage: "arrow.uturn.backward") { if let last = history.popLast() { store(last) } }.disabled(history.isEmpty)
                Button("Everything back to normal", systemImage: "arrow.counterclockwise") { save(Appearance()) }.disabled(look == Appearance())
            } footer: { Footnote(withChosen == Appearance() ? "There’s nothing to copy until you change something here. The theme and the color at the top aren’t part of it." : "Copy it as text to share it with someone else.") }
        }
        // Always in sight, as most choices are further down.
        .safeAreaInset(edge: .top, spacing: 0) { if isPinned {
            // A bar of its own, that the settings go under.
            VStack(alignment: .leading, spacing: 7) {
                Text("Preview").type(.footnote, .semibold).foregroundStyle(theme.page.muted).accessibilityHidden(true)
                LookPreview(look: withChosen, dark: dark, accent: accent)
            }
            .padding(.horizontal, 20).padding(.top, 4).padding(.bottom, 14)
            .background { theme.page.hover.shadow(color: .black.opacity(dark ? 0.5 : 0.16), radius: 7, y: 3).ignoresSafeArea(edges: .top) }
            .overlay(alignment: .bottom) { theme.page.line.frame(height: 1) }
        } }
        .navigationTitle("Appearance").navigationBarTitleDisplayMode(.inline)
        .task(id: copied) {
            guard copied > 0 else { return }
            isCopied = true
            try? await Job.sleep(for: .seconds(2))
            if !Job.isCancelled { isCopied = false }
        }
        .alert("Paste a look", isPresented: $pasting) {
            TextField("Text", text: $pasted)
            Button("Cancel", role: .cancel) {}
            Button("Use") {
                if let next = Appearance(text: pasted) { save(next) } else { space.tell("That isn’t the text of a look", error: true) }
                pasted = ""
            }
        }
        .task(id: choosing) {
            guard !choosing.isEmpty else { return }
            try? await Job.sleep(for: .milliseconds(500))
            if !Job.isCancelled { saveChosen() }
        }
        .onDisappear(perform: saveChosen)
    }

    /** Also with what isn't saved yet. */
    private var withChosen: Appearance {
        var next = look
        for (key, color) in choosing {
            if signalNames.contains(where: { $0.key == key }) { next.signals[key] = color } else if dark { next.dark[key] = color } else { next.light[key] = color }
        }
        return next
    }

    private func saveChosen() {
        guard !choosing.isEmpty else { return }
        let next = withChosen
        choosing = [:]
        save(next)
    }

    private func save(_ next: Appearance) {
        // Only what is known, and not what is usual.
        let next = Appearance(next.fields)
        guard next != look else { return }
        history.append(look)
        store(next)
    }
    private func store(_ next: Appearance) { withAnimation { space.updateSettings(["look": .object(next.fields)]) } }

    private func choice(_ path: WritableKeyPath<Appearance, String?>, usual: String) -> Binding<String> {
        Binding(get: { look[keyPath: path] ?? usual }, set: { value in
            var next = look
            next[keyPath: path] = value == usual ? nil : value
            save(next)
        })
    }

    private func options(_ title: String, _ path: WritableKeyPath<Appearance, String?>, _ all: [(String, String)], usual: String) -> some View {
        Picker(title, selection: choice(path, usual: usual)) { ForEach(all, id: \.0) { Text($0.1) } }
    }

    private func signalSet(_ name: String, _ signals: [String: String]) -> some View {
        var next = look
        next.signals = signals
        let colors = palettes(next, dark: dark, accent: space.state.accent).page.signals, isChosen = look.signals == signals, shape = RoundedRectangle(cornerRadius: 10)
        return Button { save(next) } label: {
            VStack(alignment: .leading, spacing: 7) {
                HStack(spacing: 5) { ForEach(Array(colors.enumerated()), id: \.offset) { Circle().fill(Color(hex: $1)).frame(width: 12, height: 12) } }
                Text(name).type(.subheadline).foregroundStyle(theme.page.text)
            }
            .padding(12).background(isChosen ? theme.page.accentSoft : theme.page.raised, in: shape).overlay { shape.strokeBorder(isChosen ? theme.page.accent : theme.page.line, lineWidth: isChosen ? 2.5 : 1) }
        }
        .buttonStyle(.plain).accessibilityAddTraits(isChosen ? .isSelected : [])
    }

    private func signal(_ index: Int, _ key: String, _ title: String) -> some View {
        let shown = Color(hex: palettes(withChosen, dark: dark, accent: space.state.accent).page.signals[index])
        return HStack {
            Image(systemName: index < 3 ? "flag.fill" : "calendar").foregroundStyle(shown).frame(width: 26).accessibilityHidden(true)
            Text(title)
            Spacer()
            if look.signals[key] != nil {
                Button("Normal") {
                    var next = look
                    choosing[key] = nil
                    next.signals[key] = nil
                    save(next)
                }
                .type(.footnote).buttonStyle(.borderless).accessibilityLabel("\(title) back to normal")
            }
            ColorPicker(title, selection: Binding(get: { choosing[key].map { Color(hex: $0) } ?? shown }, set: { choosing[key] = $0.hex }), supportsOpacity: false).labelsHidden()
        }
    }

    @ViewBuilder private func color(_ key: String, _ title: String) -> some View {
        let own = dark ? look.dark : look.light, other = dark ? look.light : look.dark, page = theme.page.palette
        let shown = choosing[key] ?? own[key] ?? ["background": page.background, "sidebar": theme.side.palette.background, "tasks": (theme.tasks ?? theme.page).palette.background, "text": page.text, "accent": page.accent][key]!
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                if own[key] == nil, other[key] != nil { Text("Follows \(dark ? "light" : "dark") mode").type(.footnote).foregroundStyle(.secondary) }
                if let least = ["text": 4.5, "accent": 3.0][key], let chosen = colorsFor(look, dark: dark)[key], WobboCore.contrast(chosen, page.background) < least {
                    Text("Hard to read on this background, so it may show in a clearer shade").type(.footnote).foregroundStyle(theme.page.soon)
                }
            }
            Spacer()
            if own[key] != nil || other[key] != nil {
                Button("Normal") {
                    var next = look
                    choosing[key] = nil
                    next.light[key] = nil
                    next.dark[key] = nil
                    save(next)
                }
                .type(.footnote).buttonStyle(.borderless).accessibilityLabel("\(title) back to normal")
            }
            ColorPicker(title, selection: Binding(get: { Color(hex: shown) }, set: { choosing[key] = $0.hex }), supportsOpacity: false).labelsHidden()
        }
    }
}

/** What the app looks like, with made-up tasks. */
private struct LookPreview: View {
    let look: Appearance
    let dark: Bool
    let accent: String

    var body: some View {
        let all = palettes(look, dark: dark, accent: accent)
        let theme = Theme(page: Tones(palette: all.page), side: Tones(palette: all.side), tasks: all.tasks.map(Tones.init), look: look)
        let page = theme.page, side = theme.side, shape = RoundedRectangle(cornerRadius: 12 * theme.round)
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 11) {
                Label("Inbox", systemImage: "tray")
                Label("Today", systemImage: "star").foregroundStyle(side.accent)
                Label("Home", systemImage: "list.bullet")
            }
            .type(.caption).lineLimit(1).labelStyle(.titleAndIcon).foregroundStyle(side.text).padding(12)
            .frame(width: 104, alignment: .leading).frame(maxHeight: .infinity, alignment: .top).background(side.background)
            VStack(alignment: .leading, spacing: 0) {
                Text("Today").type(.headline, .bold).foregroundStyle(page.text).padding(.horizontal, 12).padding(.top, 10).padding(.bottom, 4)
                task("Water the plants", "Yesterday", 2, theme, \.overdue)
                task("Book a table", "18:30", 1, theme, \.today)
                task("Plan the garden", "Tomorrow", 3, theme, \.tomorrow)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).background(page.background)
        }
        .frame(height: 152).clipShape(shape).overlay { shape.strokeBorder(page.line, lineWidth: 1) }
        .environment(\.theme, theme).environment(\.tones, page)
        .allowsHitTesting(false).accessibilityElement(children: .ignore).accessibilityLabel("Preview")
    }

    private func task(_ name: String, _ detail: String, _ priority: Int, _ theme: Theme, _ color: KeyPath<Tones, Color>) -> some View {
        let tones = theme.tasks ?? theme.page, shape = RoundedRectangle(cornerRadius: theme.hasCards ? 9 * theme.round : 0)
        return HStack(spacing: 8) {
            Image(systemName: "circle").fontWeight(priority < 4 ? .bold : .regular).foregroundStyle(tones.priority(priority))
            Text(name).type(.subheadline).foregroundStyle(tones.text)
            Spacer(minLength: 0)
            Text(detail).type(.caption).foregroundStyle(tones[keyPath: color])
        }
        .lineLimit(1).padding(.horizontal, theme.hasCards ? 9 : 12).padding(.vertical, theme.rowPadding)
        .background(theme.hasCards && theme.tasks == nil ? tones.raised : theme.tasks == nil ? .clear : tones.background, in: shape)
        .overlay(alignment: .bottom) {
            if theme.hasCards { shape.strokeBorder(tones.line, lineWidth: 1) } else if theme.look.style == nil { tones.line.frame(height: 1).padding(.leading, 12) }
        }
        .padding(.horizontal, theme.hasCards ? 8 : 0).padding(.bottom, theme.hasCards ? 5 : 0)
    }
}

extension EnvironmentValues {
    /** Whether dark mode is on, also on a page that has other colors. */
    @Entry var isNight = false
}
