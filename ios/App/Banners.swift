// What people should know, above their tasks.

import SwiftUI
import WobboCore

/** When this project is also here as one of someone else, to merge them. */
struct DoubleBanner: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.open) private var open
    let project: Project
    @State private var busy = false
    /** What merging does. */
    @State private var about: String?
    @State private var keeping = false

    var body: some View {
        if let double = space.state.data.doubles.first(where: { $0.projectId == project.id || $0.otherId == project.id }) {
            let input: Fields = ["project_id": .string(double.projectId), "into": .string(double.otherId)]
            VStack(alignment: .leading, spacing: 9) {
                Text("You have this project twice").type(.subheadline, .semibold)
                Text("One is yours and one is of \(double.owner). Merge them to work in the same project together.").type(.subheadline)
                HStack {
                    Button("Merge…") { send("POST", input.merging(["preview": true]) { $1 }) { about = describeMerge($0, owner: double.owner) } }.buttonStyle(.borderedProminent).tint(tones.fill).foregroundStyle(tones.onAccent)
                    Button("Keep both") { keeping = true }.buttonStyle(.bordered)
                }
                .disabled(busy)
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(14).background(tones.accentSoft, in: .rect(cornerRadius: 14)).listRowSeparator(.hidden)
            .alert("Merge “\(double.name)” into the one of \(double.owner)?", isPresented: Binding(get: { about != nil }, set: { if !$0 { about = nil } }), presenting: about) { _ in
                Button("Merge projects") {
                    send("POST", input) { _ in
                        space.tell("Merged. You and \(double.owner) now use the same project")
                        if project.id != double.otherId { open(.project(double.otherId)) }
                    }
                }
                Button("Cancel", role: .cancel) {}
            } message: { Text($0) }
            .alert("Keep both projects?", isPresented: $keeping) {
                Button("Keep both") { send("DELETE", input) { _ in } }
                Button("Cancel", role: .cancel) {}
            } message: { Text("Each stays as it is, and Wobbo doesn’t ask this again.") }
        }
    }

    private func send(_ method: String, _ input: Fields, _ then: @escaping @MainActor (Fields) -> Void) {
        busy = true
        Job {
            if let answer = await space.request(method, "/me/doubles", input) { then(answer) }
            busy = false
        }
    }
}

/** What administrators want everyone to know, and what is wrong with the server for them. Both until someone hides it. */
struct ServerNotes: View {
    @Environment(Space.self) private var space
    @Environment(\.openURL) private var openURL
    @AppStorage("announcement") private var seen = ""
    @AppStorage("server problems") private var known = ""

    var body: some View {
        let server = space.state.data.server, problems = server.problems.map { "\($0.name) \($0.since ?? 0)" }.joined(separator: ", ")
        if !server.announcement.isEmpty, server.announcement != seen { Note(icon: "megaphone", text: server.announcement) { seen = server.announcement } }
        if let first = server.problems.first, problems != known {
            Note(icon: "exclamationmark.shield", text: "\(first.title)\(server.problems.count > 1 ? ", and \(server.problems.count - 1) more" : "").", action: "See what’s wrong") { if let url = URL(string: "\(space.account.server)/admin") { openURL(url) } } hide: { known = problems }
        }
    }

    private struct Note: View {
        @Environment(\.tones) private var tones
        @Environment(\.theme) private var theme
        let icon: String
        let text: String
        var action: String?
        var run: () -> Void = {}
        let hide: () -> Void

        init(icon: String, text: String, hide: @escaping () -> Void) { (self.icon, self.text, self.hide) = (icon, text, hide) }
        init(icon: String, text: String, action: String, run: @escaping () -> Void, hide: @escaping () -> Void) { (self.icon, self.text, self.action, self.run, self.hide) = (icon, text, action, run, hide) }

        var body: some View {
            HStack(alignment: .firstTextBaseline, spacing: 11) {
                Image(systemName: icon).foregroundStyle(tones.accent)
                VStack(alignment: .leading, spacing: 6) {
                    MarkedText(content: text).type(.subheadline)
                    if let action { Button(action, action: run).buttonStyle(.borderless).foregroundStyle(.tint).type(.subheadline, .semibold) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Button("Hide", systemImage: "xmark") { withAnimation { hide() } }.labelStyle(.iconOnly).buttonStyle(.borderless).foregroundStyle(tones.muted)
            }
            .padding(13).background(tones.hover, in: .rect(cornerRadius: 12 * theme.round)).listRowSeparator(.hidden)
        }
    }
}

/** Who is in a project. */
struct PeopleRow: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    let project: Project
    let show: () -> Void

    var body: some View {
        let members = space.state.members(of: project.id)
        if members.count > 1 {
            Button(action: show) {
                HStack(spacing: -7) {
                    ForEach(members.prefix(6)) { Avatar(id: $0.id, name: $0.name, size: 26).overlay { Circle().strokeBorder(tones.background, lineWidth: 2).padding(-2) } }
                    if members.count > 6 { Text("+\(members.count - 6)").type(.footnote).foregroundStyle(tones.muted).padding(.leading, 13) }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).accessibilityElement(children: .ignore).accessibilityAddTraits(.isButton).accessibilityLabel("Shared with \(members.filter { $0.id != space.state.me }.map(\.name).joined(separator: ", "))")
        }
    }
}

/** At the top of a project that is put away. */
struct ArchivedNote: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    let project: Project

    var body: some View {
        HStack {
            Label("Archived", systemImage: "archivebox").foregroundStyle(tones.muted)
            Spacer()
            if project.ownerId == space.state.me { Button("Take out") { withAnimation { space.archive(project, false) } }.buttonStyle(.borderless).foregroundStyle(.tint).accessibilityLabel("Take out of the archive") }
        }
        .type(.subheadline).listRowSeparator(.hidden)
    }
}

private func milliseconds(_ date: Date) -> Int64 { Int64(date.timeIntervalSince1970 * 1000) }

/** Tells that this account doesn't stay. */
struct DemoPill: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.open) private var open
    let until: Int64
    @State private var explaining = false
    @State private var deleting = false

    var body: some View {
        TimelineView(.periodic(from: .now, by: 15)) { time in
            let left = timeLeft(until, milliseconds(time.date))
            Button { explaining = true } label: { Label { Text("Demo · \(left) left") } icon: { ring(milliseconds(time.date)) }.type(.subheadline, .semibold).frame(maxWidth: .infinity).padding(.vertical, 2) }
                .foregroundStyle(tones.text)
                .alert("This is a demo account", isPresented: $explaining) {
                    Button("Use it on another device") { DemoDevices.wanted.now = true; open(.account) }
                    Button("Delete now…", role: .destructive) { deleting = true }
                    Button("Close", role: .cancel) {}
                } message: { Text("Try anything you like. In \(left), on \(moment(until)), it’s deleted with everything in it.") }
                .deletesDemo($deleting)
        }
        .listRowBackground(tones.background.overlay(tones.soon.opacity(0.2)))
    }

    /** Fills up as the time passes. */
    private func ring(_ now: Int64) -> some View {
        let from = space.state.user?.createdAt ?? until, spent = until > from ? min(1, max(0, Double(now - from) / Double(until - from))) : 1
        return ZStack {
            Circle().stroke(tones.soon.opacity(0.35), lineWidth: 2.5)
            Circle().trim(from: 0, to: spent).stroke(tones.soon, lineWidth: 2.5).rotationEffect(.degrees(-90))
        }
        .frame(width: 15, height: 15).accessibilityHidden(true)
    }
}

extension View {
    /** Ask before deleting the demo account. Without typing the address, as there is little to lose. */
    func deletesDemo(_ asking: Binding<Bool>) -> some View { modifier(DeletesDemo(asking: asking)) }
}

private struct DeletesDemo: ViewModifier {
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @Binding var asking: Bool

    func body(content: Content) -> some View {
        content.alert("Delete this demo now?", isPresented: $asking) {
            Button("Delete demo", role: .destructive) {
                guard let email = space.state.user?.email else { return }
                Job { if await space.request("POST", "/me/delete", ["email": .string(email)]) != nil { await model.remove(space.account.key) } }
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text("With everything in it, on all of your devices. This can’t be undone.") }
    }
}

/** What to enter on another device, as a demo account has no password. */
struct DemoDevices: View {
    @Observable @MainActor final class Wanted { var now = false }
    /** Whether they just asked for this, to point it out and show a code right away. */
    @MainActor static let wanted = Wanted()

    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    let email: String
    @State private var code = ""
    @State private var glows = false

    var body: some View {
        Section {
            line("Server", host(space.account))
            line("Demo address", email)
            if !code.isEmpty { line("Sign-in code", code, large: true) }
            Button(code.isEmpty ? "Show a code" : "New code") { create() }
        } header: { Text("Use this demo on another device") } footer: { Footnote("Open the address of this server there and choose “Use my demo on this device”. Then enter this. A code works once, for 10 minutes.") }
            .listRowBackground(tones.raised.overlay(tones.accent.opacity(glows ? 0.38 : 0.15)))
            .onChange(of: Self.wanted.now, initial: true) { _, now in
                guard now else { return }
                Self.wanted.now = false
                if code.isEmpty { create() }
                glows = true
                Job {
                    try? await Job.sleep(for: .seconds(1.4))
                    withAnimation(.easeOut(duration: 1)) { glows = false }
                }
            }
    }

    private func create() { Job { if let made = await space.request("POST", "/me/demo/code") { code = made["code"]?.text ?? "" } } }

    private func line(_ name: String, _ value: String, large: Bool = false) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Footnote(name)
                Text(value).font(large ? .title3.monospaced().weight(.semibold) : .subheadline.monospaced())
                    .padding(.horizontal, 7).padding(.vertical, 3).background(tones.hover, in: .rect(cornerRadius: 6))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = value }.labelStyle(.iconOnly).buttonStyle(.borderless).foregroundStyle(tones.accent).accessibilityLabel("Copy: \(name)")
        }
    }
}
