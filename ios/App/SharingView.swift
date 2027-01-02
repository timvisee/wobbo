// People in a project, who takes turns, and links for others.

import SwiftUI
import WobboCore

struct ShareSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @Environment(\.tones) private var tones
    let id: String
    @State private var links = false
    @State private var email = ""
    @State private var busy = false
    @State private var problem = ""
    @State private var removing: Member?
    /** Who becomes the owner. */
    @State private var passing: Member?
    @State private var invites: [Invite] = []
    @State private var inviting = false
    /** The invite link to stop. */
    @State private var revoking: Invite?

    var body: some View {
        let state = space.state
        NavigationStack {
            if let project = state.project(id) {
                let owner = project.ownerId == state.me, members = state.members(of: id)
                PageForm {
                    if owner { Picker("Share with", selection: $links) { Text("People").tag(false); Text("Guest links").tag(true) }.pickerStyle(.segmented) }
                    if links { GuestLinks(project: project) } else {
                        if owner { adding(members) }
                        Section {
                            ForEach(members) { member in
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(member.id == state.me ? "\(member.name) (you)" : member.name)
                                        Footnote(member.email)
                                    }
                                    Spacer()
                                    if member.id == project.ownerId { Footnote("Owner") }
                                    else if owner { Menu("Actions for \(member.name)", systemImage: "ellipsis") {
                                        if !member.disabled { Button("Make owner…", systemImage: "person") { passing = member } }
                                        Button("Remove from project…", systemImage: "xmark", role: .destructive) { removing = member }
                                    }.labelStyle(.iconOnly).buttonStyle(.borderless) }
                                }
                            }
                        } header: { Text("People") } footer: { if !owner { Footnote("Only \(state.person(id, project.ownerId)?.name ?? "the owner") can add people and create guest links, as the owner of this project.") } }
                        if owner { inviteLinks }
                    }
                }
                .navigationTitle("Share “\(project.name)”").navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
                .alert("Remove \(removing?.name ?? "") from “\(project.name)”?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), presenting: removing) { member in
                    Button("Remove \(member.name)", role: .destructive) { space.removeMember(project, member.id) }
                    Button("Cancel", role: .cancel) {}
                } message: { _ in Text("Their tasks stay in the project, without them.") }
                .alert("Make \(passing?.name ?? "") the owner of “\(project.name)”?", isPresented: Binding(get: { passing != nil }, set: { if !$0 { passing = nil } }), presenting: passing) { member in
                    Button("Make owner", role: .destructive) { Job { if await space.request("PUT", "/projects/\(id)/owner", ["user_id": .string(member.id)]) != nil { space.tell("\(member.name) is the owner now") } } }
                    Button("Cancel", role: .cancel) {}
                } message: { Text("You stay in the project, but only \($0.name) can share, archive or delete it then, and make you the owner again. Guest links and invite links keep working.") }
            }
        }
        // The one on the page is behind this.
        .overlay(alignment: .bottom) { MessageNote().padding(.bottom, 12) }
        .task { await reload() }
        .alert("Revoke this invite link?", isPresented: Binding(get: { revoking != nil }, set: { if !$0 { revoking = nil } }), presenting: revoking) { invite in
            Button("Revoke", role: .destructive) { Job { if await space.request("DELETE", "/invites/\(invite.token)") != nil { await reload() } } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in Text("Nobody can join with it anymore. Those who did already stay.") }
        .sheet(isPresented: $inviting) { InviteSheet(id: id) { Job { await reload() } } }
    }

    private func reload() async { if space.state.project(id)?.ownerId == space.state.me, let all: [Invite] = await space.load("/projects/\(id)/invites", keep: false) { invites = all } }

    private func adding(_ members: [Member]) -> some View {
        Section {
            HStack {
                TextField("Email address of someone here", text: $email).keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit { add(email.trimmed, email.trimmed) }
                Button("Add") { add(email.trimmed, email.trimmed) }.buttonStyle(.borderless).foregroundStyle(email.trimmed.isEmpty || busy ? AnyShapeStyle(tones.muted) : AnyShapeStyle(.tint)).disabled(email.trimmed.isEmpty || busy)
            }
            .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
            // People from other projects, who are likely to be meant again.
            let here = Set(members.map(\.id)), known = Dictionary(space.state.data.members.values.joined().filter { !here.contains($0.id) }.map { ($0.id, $0) }) { first, _ in first }.values.sorted { $0.name < $1.name }
            ForEach(known.prefix(6)) { member in Button("Add \(member.name)", systemImage: "person.badge.plus") { add(member.email, member.name) }.foregroundStyle(.tint).disabled(busy) }
        } footer: { if !problem.isEmpty { Text(problem).type(.footnote).foregroundStyle(tones.danger) } }
    }

    private func add(_ address: String, _ name: String) {
        guard !address.isEmpty, !busy else { return }
        (busy, problem) = (true, "")
        Job {
            if await space.request("POST", "/projects/\(id)/members", ["email": .string(address)], refused: { problem = $0 }) != nil {
                if address == email.trimmed { email = "" }
                space.tell("Shared with \(name)")
            }
            busy = false
        }
    }

    private var inviteLinks: some View {
        Section("Invite links") {
            ForEach(invites) { invite in
                VStack(alignment: .leading, spacing: 4) {
                    LinkRow(link: "\(space.account.server)/invite/\(invite.token)", about: "invite link")
                    Footnote("\(invite.maxUses == 1 ? "Works once" : "Used \(invite.uses) of \(invite.maxUses) times") · Expires \(moment(invite.expiresAt))")
                }
                .swipeActions { Button("Revoke", systemImage: "trash") { revoking = invite }.tint(.red) }
                .contextMenu { Button("Revoke", systemImage: "trash", role: .destructive) { revoking = invite } }
            }
            Button("Create an invite link", systemImage: "link") { inviting = true }.foregroundStyle(.tint)
        }
    }
}

/** Says for a moment that it worked. */
struct CopyButton: View {
    let title: String
    let text: String
    @State private var copied = 0
    @State private var isCopied = false

    var body: some View {
        Button(isCopied ? "Copied" : title, systemImage: isCopied ? "checkmark" : "doc.on.doc") {
            UIPasteboard.general.string = text
            copied += 1
        }
        .contentTransition(.symbolEffect(.replace)).sensoryFeedback(.success, trigger: copied)
        .task(id: copied) {
            guard copied > 0 else { return }
            isCopied = true
            try? await Job.sleep(for: .seconds(2))
            if !Job.isCancelled { isCopied = false }
        }
    }
}

struct LinkRow: View {
    let link: String
    /** What it's for, as there can be several. */
    var about = "link"
    var body: some View {
        HStack {
            Text(link.components(separatedBy: "://").last ?? link).lineLimit(1).truncationMode(.middle).type(.subheadline)
            Spacer()
            CopyButton(title: "Copy \(about)", text: link)
            ShareLink(item: URL(string: link)!) { Label("Share \(about)", systemImage: "square.and.arrow.up") }
        }
        .labelStyle(.iconOnly).buttonStyle(.borderless)
    }
}

private let hour: Int64 = 3_600_000

private struct InviteSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @Environment(\.tones) private var tones
    let id: String
    let created: () -> Void
    @State private var period = 168 * hour
    @State private var uses = 1
    @State private var email = ""
    @State private var busy = false
    @State private var problem = ""

    var body: some View {
        NavigationStack {
            PageForm {
                Section {
                    Picker("Expires", selection: $period) { Text("In 1 hour").tag(hour); Text("In 1 day").tag(24 * hour); Text("In 7 days").tag(168 * hour); Text("In 30 days").tag(720 * hour) }
                    Stepper("Works \(uses == 1 ? "once" : "\(uses) times")", value: $uses, in: 1...1000).foregroundStyle(tones.text, tones.hover)
                    if space.state.data.server.mail { TextField("Send it by email (optional)", text: $email).keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled() }
                } footer: {
                    VStack(alignment: .leading, spacing: 4) {
                        Footnote(space.state.user?.isAdmin == true ? "Whoever opens the link can create an account if they have none." : "The link is only for people who already have an account.")
                        if !problem.isEmpty { Text(problem).type(.footnote).foregroundStyle(tones.danger) }
                    }
                }
            }
            .navigationTitle("Invite link").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Create", action: create).disabled(busy) }
            }
        }
        .presentationDetents([.medium])
    }

    private func create() {
        let to = email.trimmed
        var body: Fields = ["expires_at": .int(now() + period), "max_uses": JSON(uses)]
        if !to.isEmpty { body["email"] = .string(to) }
        (busy, problem) = (true, "")
        Job {
            if let made = await space.request("POST", "/projects/\(id)/invites", body, refused: { problem = $0 }) {
                if let error = made["mail_error"]?.text { space.tell("The link is ready, but the email wasn’t sent. \(error)", error: true) } else if !to.isEmpty { space.tell("Sent to \(to)") }
                dismiss()
                created()
            }
            busy = false
        }
    }
}

/** Links that let people without an account use a project. */
private struct GuestLinks: View {
    @Environment(Space.self) private var space
    let project: Project
    @State private var all: [GuestLink] = []
    @State private var editing: Edited?
    @State private var deleting: GuestLink?

    struct Edited: Identifiable {
        let link: GuestLink?
        var id: String { link?.id ?? "" }
    }

    var body: some View {
        Section {
            ForEach(all) { link in
                VStack(alignment: .leading, spacing: 5) {
                    Toggle(isOn: Binding(get: { link.enabled }, set: { on in send("PATCH", link, ["enabled": .bool(on)]) })) { Text(link.name).type(.headline) }
                    Footnote(link.can.text)
                    Footnote(state(link))
                    if link.enabled, !link.expired { LinkRow(link: "\(space.account.server)/shared/\(link.token)", about: "link “\(link.name)”") }
                }
                .swipeActions { Button("Delete", systemImage: "trash") { deleting = link }.tint(.red); Button("Edit", systemImage: "pencil") { editing = Edited(link: link) } }
                .contextMenu { Button("Edit", systemImage: "pencil") { editing = Edited(link: link) }; Button("Delete", systemImage: "trash", role: .destructive) { deleting = link } }
            }
            if space.state.data.server.guestLinks { Button("New guest link", systemImage: "plus") { editing = Edited(link: nil) }.foregroundStyle(.tint) }
        } footer: {
            // On a section, these would be there for each of its rows.
            Footnote(space.state.data.server.guestLinks ? "For people without an account. Whoever has the link can use this project within the limits you choose." : "Guest links are turned off on this server, so these don’t work now.")
                .task { await reload() }
                .sheet(item: $editing) { each in GuestLinkEditor(project: project, link: each.link) { Job { await reload() } } }
                .alert("Delete the link “\(deleting?.name ?? "")”?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }), presenting: deleting) { link in
                    Button("Delete link", role: .destructive) { send("DELETE", link) }
                    Button("Cancel", role: .cancel) {}
                } message: { _ in Text("It stops working for everyone who has it.") }
        }
    }

    private func state(_ link: GuestLink) -> String {
        [
            link.enabled ? nil : "Turned off", link.hasPassword ? "Password" : nil, link.expiresAt.map { "\(link.expired ? "Expired" : "Expires") \(moment($0))" },
            link.lastUsedAt.map { "Last used \(inText(localDate(ms: $0), today: space.state.today))" } ?? "Not used yet",
        ].compactMap { $0 }.joined(separator: " · ")
    }

    private func reload() async { if let fresh: [GuestLink] = await space.load("/projects/\(project.id)/links", keep: false) { all = fresh } }
    private func send(_ method: String, _ link: GuestLink, _ body: Fields? = nil) { Job { if await space.request(method, "/links/\(link.id)", body) == nil, method == "DELETE" { return }; await reload() } }
}

private struct GuestLinkEditor: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @Environment(\.tones) private var tones
    let project: Project
    let link: GuestLink?
    let done: () -> Void
    @State private var can = Can.presets[1].can
    @State private var name = ""
    /** Zero for never, and negative to leave it. */
    @State private var period: Int64 = 0
    @State private var protect = false
    @State private var password = ""
    @State private var busy = false
    @State private var problem = ""

    var body: some View {
        let preset = Can.presets.first { $0.can.isSame(can) }
        let ready = (can.view || can.add) && (!protect || password.count >= 4 || (password.isEmpty && link?.hasPassword == true))
        NavigationStack {
            PageForm {
                Section {
                    ForEach(Can.presets, id: \.name) { option in
                        Button { can = option.can } label: {
                            HStack {
                                Label { VStack(alignment: .leading) { Text(option.name); Footnote(option.about) } } icon: { Image(systemName: option.icon).foregroundStyle(tones.accent) }
                                Spacer()
                                if option.name == preset?.name { Image(systemName: "checkmark").foregroundStyle(tones.accent) }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).accessibilityAddTraits(option.name == preset?.name ? .isSelected : [])
                    }
                }
                Section("People with the link can") {
                    // Some only make sense together with others.
                    toggle("See tasks", can.view) { on in if on { (can.view, can.done) = (true, true) } else { (can.view, can.change, can.complete, can.clear) = (false, false, false, false) } }
                    toggle("See checked off tasks", can.done && can.view) { on in if on { (can.view, can.done) = (true, true) } else { (can.done, can.clear) = (false, false) } }
                    toggle("Add tasks", can.add) { can.add = $0 }
                    toggle("Check off tasks", can.complete) { (can.complete, can.view) = ($0, can.view || $0) }
                    toggle("Change tasks", can.change) { (can.change, can.view) = ($0, can.view || $0) }
                    toggle("Delete checked off tasks", can.clear) { (can.clear, can.view, can.done) = ($0, can.view || $0, can.done || $0) }
                }
                Section {
                    TextField(preset?.name ?? "Guest link", text: $name)
                } header: { Text("Name") } footer: { Footnote(can.view ? "Only you see this." : "Shown to people who open the link, instead of the name of the project.") }
                Section {
                    Picker("Expires", selection: $period) {
                        if let at = link?.expiresAt { Text(moment(at)).tag(Int64(-1)) }
                        Text("In 1 day").tag(24 * hour); Text("In 7 days").tag(168 * hour); Text("In 30 days").tag(720 * hour); Text("In a year").tag(8760 * hour); Text("Never").tag(Int64(0))
                    }
                    Toggle("Ask for a password", isOn: $protect)
                    // Shown, as it's meant to be told to others.
                    if protect { TextField(link?.hasPassword == true ? "Unchanged" : "Something easy to tell", text: $password).textInputAutocapitalization(.never).autocorrectionDisabled() }
                } footer: { if !problem.isEmpty { Text(problem).type(.footnote).foregroundStyle(tones.danger) } else if protect, !ready, can.view || can.add { Footnote("The password needs at least 4 characters.") } }
            }
            .navigationTitle(link == nil ? "New guest link" : "Edit guest link").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button(link == nil ? "Create" : "Save") { save(name.trimmed.isEmpty ? preset?.name ?? "Guest link" : name.trimmed) }.disabled(!ready || busy) }
            }
        }
        .onAppear { if let link { (can, name, protect, period) = (link.can, link.name, link.hasPassword, link.expiresAt == nil ? 0 : -1) } }
    }

    private func toggle(_ title: String, _ on: Bool, _ set: @escaping @MainActor (Bool) -> Void) -> some View { Toggle(title, isOn: Binding(get: { on }, set: { set($0) })) }

    private func save(_ name: String) {
        var input = can.fields
        input["name"] = .string(name)
        if period >= 0 { input["expires_at"] = period > 0 ? .int(now() + period) : .null }
        if !protect { input["password"] = .null } else if !password.isEmpty { input["password"] = .string(password) }
        (busy, problem) = (true, "")
        Job {
            if await space.request(link == nil ? "POST" : "PATCH", link.map { "/links/\($0.id)" } ?? "/projects/\(project.id)/links", input, refused: { problem = $0 }) != nil {
                dismiss()
                done()
            }
            busy = false
        }
    }
}

/** Who takes turns with a task. */
struct TurnsSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let task: Task
    @State private var turns: [String] = []
    @State private var rule = "FREQ=WEEKLY"
    @State private var roughly = false

    var body: some View {
        let members = space.state.members(of: task.projectId)
        NavigationStack {
            PageForm {
                Section {
                    ForEach(turns, id: \.self) { id in
                        HStack {
                            Text("\((turns.firstIndex(of: id) ?? 0) + 1)").foregroundStyle(.secondary).frame(width: 22)
                            Text(members.first { $0.id == id }?.name ?? "")
                            Spacer()
                            Button("Leave out \(members.first { $0.id == id }?.name ?? "")", systemImage: "minus.circle") { turns.removeAll { $0 == id } }.labelStyle(.iconOnly).buttonStyle(.borderless)
                        }
                    }
                    .onMove { turns.move(fromOffsets: $0, toOffset: $1) }
                    ForEach(members.filter { !turns.contains($0.id) && !$0.disabled }) { member in Button(member.name, systemImage: "plus") { turns.append(member.id) }.foregroundStyle(.tint) }
                } footer: { Footnote(turns.count == 1 ? "Add someone else, as it takes two to take turns." : "Completing the task gives it to the next person. Hold someone to change the order.") }
                if task.recurrence == nil {
                    Section {
                        Picker("Repeats", selection: $rule) { Text("Every day").tag("FREQ=DAILY"); Text("Every week").tag("FREQ=WEEKLY"); Text("Every 2 weeks").tag("FREQ=WEEKLY;INTERVAL=2"); Text("Every month").tag("FREQ=MONTHLY") }
                        Toggle("Roughly, whenever it suits", isOn: $roughly)
                    } footer: { Footnote("Taking turns needs a task that repeats.") }
                }
            }
            .navigationTitle("Take turns").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        if !turns.isEmpty || !task.turns.isEmpty { space.setTurns(task, turns, repeating: turns.isEmpty ? nil : rule + (roughly ? ";FLEX=1" : "")) }
                        dismiss()
                    }
                    .disabled(turns.count == 1)
                }
            }
        }
        .onAppear { turns = turnsOf(task, members: members).map(\.id) }
    }
}
