// What happened: notifications, activity and the trash.

import SwiftUI
import WobboCore

/** A list that comes from the server a part at a time. Gives the items, whether they can't be shown, and a way to get more. */
private struct Feed<Item: Codable & Sendable & Identifiable, Content: View>: View where Item.ID == String {
    @Environment(Space.self) private var space
    let path: String
    @ViewBuilder let content: ([Item]?, Bool, (() -> Void)?) -> Content
    @State private var first: FeedPage<Item>?
    @State private var missing = false
    @State private var older: [Item] = []
    /** Where the rest starts, once there is more than the first part. */
    @State private var cursor: String??
    @State private var busy = false

    var body: some View {
        let ids = Set(first?.items.map(\.id) ?? []), next = cursor ?? first?.nextCursor
        content(first.map { $0.items + older.filter { !ids.contains($0.id) } }, missing, next == nil || busy || !space.connection.online ? nil : { more(next!) })
            .loads(path, into: $first, missing: $missing)
    }

    private func more(_ from: String) {
        busy = true
        Job {
            if let page: FeedPage<Item> = await space.more(path, after: from) {
                let known = Set(older.map(\.id))
                older += page.items.filter { !known.contains($0.id) }
                cursor = .some(page.nextCursor)
            }
            busy = false
        }
    }
}

private struct MoreButton: View {
    let more: (() -> Void)?
    var body: some View { if let more { Button("Show more", action: more).foregroundStyle(.tint).listRowSeparator(.hidden) } }
}

@MainActor private func timeOf(_ at: Int64, _ state: Overview) -> String { formatTime(localTime(Date(timeIntervalSince1970: Double(at) / 1000)), hour12: state.hour12) }

struct NoticesView: View {
    @Environment(\.tones) private var tones
    @Environment(\.open) private var open
    @Environment(\.openURL) private var openURL
    @Environment(Space.self) private var space
    /** Read here, which the server may not know yet. */
    @State private var read = Set<String>()

    private func isRead(_ notice: Notice) -> Bool { notice.readAt != nil || read.contains(notice.id) }

    var body: some View {
        let state = space.state
        Feed<Notice, _>(path: "/notices") { items, missing, more in
            PageList {
                ForEach(groupNotices(items ?? [], isRead: isRead)) { group in
                    Button { show(group, items ?? []) } label: { row(group) }.buttonStyle(.plain).listRowBackground(group.isUnread ? tones.accentSoft.opacity(0.45) : Color.clear)
                }
                MoreButton(more: more)
            }
            .overlay {
                if items?.isEmpty == true { ContentUnavailableView("All quiet", systemImage: "bell", description: Text("You’ll see it here when someone assigns you a task or comments, and when a task is due.")) }
                else if items == nil, missing { ContentUnavailableView("Not available right now", systemImage: "wifi.slash", description: Text("They show up once you’re connected again.")) }
                else if items == nil { ProgressView() }
            }
            .toolbar {
                ToolbarItem(placement: .secondaryAction) {
                    Button("Mark all as read", systemImage: "checkmark") {
                        guard let latest = items?.first else { return }
                        read.formUnion(items!.map(\.id))
                        space.readAll(upTo: latest)
                    }
                    .disabled(state.data.unread.isEmpty || items?.isEmpty != false)
                }
                ToolbarItem(placement: .secondaryAction) { Button("Choose what to get", systemImage: "gearshape") { open(.reminders) } }
            }
        }
        .refreshable { await space.synchronize() }
        .navigationTitle("Notifications").navigationBarTitleDisplayMode(.inline)
    }

    private func row(_ group: NoticeGroup) -> some View {
        let state = space.state, first = group.first, several = group.ids.count > 1, day = localDate(ms: first.at)
        return HStack(alignment: .top, spacing: 12) {
            if first.isProblem { mark("exclamationmark.triangle", tones.danger) } else if first.kind == "due" { mark("clock", tones.accent) } else if first.kind == "turn" { mark("person", tones.accent) }
            else { Avatar(id: first.actorId, name: first.actor ?? "?", size: 30) }
            VStack(alignment: .leading, spacing: 2) {
                Text(several ? "\(group.ids.count) tasks" : first.title).type(.subheadline, .semibold).lineLimit(2)
                Text(several ? "\(first.actor.flatMap { $0.isEmpty ? nil : $0 } ?? "Someone") assigned these to you" : state.describe(first)).type(.footnote).foregroundStyle(tones.muted).lineLimit(first.isProblem ? nil : 3)
                if !several, first.taskId != nil, let project = state.project(first.projectId), !project.isInbox { Text(project.name).type(.caption).foregroundStyle(tones.muted) }
            }
            Spacer(minLength: 0)
            VStack(alignment: .trailing, spacing: 6) {
                Text(day == state.today ? timeOf(first.at, state) : formatDate(day, today: state.today)).type(.caption).foregroundStyle(tones.muted)
                if group.isUnread { Circle().fill(tones.accent).frame(width: 8, height: 8).accessibilityLabel("Unread") }
            }
        }
        .contentShape(Rectangle()).accessibilityElement(children: .combine)
    }

    private func mark(_ icon: String, _ color: Color) -> some View { Image(systemName: icon).imageScale(.small).foregroundStyle(color).frame(width: 30, height: 30).background(color.opacity(0.14), in: .circle).accessibilityHidden(true) }

    private func show(_ group: NoticeGroup, _ items: [Notice]) {
        let first = group.first
        space.read(items.filter { group.ids.contains($0.id) && !isRead($0) })
        read.formUnion(group.ids)
        // Something to do about on the website.
        if first.isProblem { openURL(URL(string: space.account.server + (first.kind == "problem" ? "/admin" : "/settings/data"))!) }
        else if group.ids.count > 1 { open(.assigned) } else if let task = first.taskId { open(.task(task)) } else { open(.project(first.projectId)) }
    }
}

struct ActivityView: View {
    @Environment(Space.self) private var space
    @State var projectId: String?
    @State private var person: String?

    init(projectId: String?) { _projectId = State(initialValue: projectId) }

    var body: some View {
        let state = space.state
        let members = projectId.map { state.members(of: $0) } ?? Array(state.data.members.values.joined())
        let people = Dictionary(members.map { ($0.id, $0) }) { first, _ in first }.values.sorted { $0.name.lowercased() < $1.name.lowercased() }
        let query = [projectId.map { "project_id=\($0)" }, person.map { "user_id=\($0)" }].compactMap { $0 }.joined(separator: "&")
        Feed<Entry, _>(path: "/activity?\(query)") { items, missing, more in
            let days = Dictionary(grouping: items ?? []) { localDate(ms: $0.at) }
            PageList {
                ForEach(days.keys.sorted(by: >), id: \.self) { day in
                    Section { ForEach(state.grouped(days[day]!)) { EntryRow(group: $0, showProject: projectId == nil) } } header: { Heading(formatPastDay(day, today: state.today)) }
                }
                MoreButton(more: more)
            }
            .overlay {
                if items?.isEmpty == true { ContentUnavailableView("No activity yet", systemImage: "clock", description: Text("Shows who adds, changes and completes tasks.")) }
                else if items == nil, missing { ContentUnavailableView("Not available right now", systemImage: "wifi.slash", description: Text("Activity can be seen offline once you have opened this page before.")) }
                else if items == nil { ProgressView() }
            }
        }
        .id(query)
        .refreshable { await space.synchronize() }
        .navigationTitle("Activity").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Menu("Filter", systemImage: projectId == nil && person == nil ? "line.3.horizontal.decrease.circle" : "line.3.horizontal.decrease.circle.fill") {
                    Picker("Project", selection: Binding(get: { projectId }, set: { next in
                        projectId = next
                        // Or nothing is found, without showing why.
                        if let next, !state.members(of: next).contains(where: { $0.id == person }) { person = nil }
                    })) {
                        Text("All projects").tag(String?.none)
                        ForEach(state.data.projects) { Text($0.name).tag(Optional($0.id)) }
                    }
                    .pickerStyle(.menu)
                    if people.count > 1 {
                        Picker("Person", selection: $person) {
                            Text("Everyone").tag(String?.none)
                            ForEach(people) { Text($0.id == state.me ? "\($0.name) (you)" : $0.name).tag(Optional($0.id)) }
                        }
                        .pickerStyle(.menu)
                    }
                }
            }
        }
    }
}

private struct EntryRow: View {
    @Environment(\.tones) private var tones
    @Environment(\.open) private var open
    @Environment(Space.self) private var space
    let group: EntryGroup
    let showProject: Bool
    @State private var unfolded = false

    var body: some View {
        let state = space.state, entry = group.entries[0], several = group.entries.count > 1
        HStack(alignment: .top, spacing: 12) {
            Avatar(id: entry.user?.id, name: entry.user?.name ?? "?")
            VStack(alignment: .leading, spacing: 2) {
                if entry.taskId != nil, !several { Text(plainOf(entry.content)).type(.subheadline, .semibold).lineLimit(2) }
                Text("\(state.who(entry)) \(group.text)").type(.footnote)
                if !several, entry.task == "trash" { Text("In the trash").type(.caption).foregroundStyle(tones.muted) }
                if several, unfolded { ForEach(group.entries) { each in Button(plainOf(each.content)) { show(each) }.type(.footnote).foregroundStyle(each.task == "gone" ? tones.muted : tones.accent).buttonStyle(.plain).padding(.vertical, 3) } }
                else if several { Text(group.entries.map { plainOf($0.content) }.joined(separator: ", ")).type(.caption).foregroundStyle(tones.muted).lineLimit(1) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: .trailing, spacing: 2) {
                Text(timeOf(entry.at, state))
                if showProject, let project = state.project(entry.projectId) { Text(project.name).lineLimit(1) }
            }
            .type(.caption).foregroundStyle(tones.muted).frame(maxWidth: 110, alignment: .trailing)
        }
        .contentShape(Rectangle()).onTapGesture { if several { withAnimation { unfolded.toggle() } } else { show(entry) } }
        .accessibilityAddTraits(.isButton)
    }

    private func show(_ entry: Entry) { if entry.task == "trash" { open(.trash) } else if entry.task != "gone", let task = entry.taskId { open(.task(task)) } }
}

/** What happened to a task, for who wants to know. */
struct TaskActivity: View {
    @Environment(Space.self) private var space
    let id: String
    @State private var shown = false

    var body: some View {
        DisclosureGroup("Activity", isExpanded: $shown) {
            if shown {
                Feed<Entry, _>(path: "/tasks/\(id)/activity") { items, missing, more in
                    ForEach(items ?? []) { entry in
                        HStack(alignment: .firstTextBaseline) {
                            Text("\(space.state.who(entry)) \(space.state.describe(entry))").type(.footnote)
                            Spacer()
                            Ago(at: entry.at)
                        }
                    }
                    if items == nil { if missing { Footnote("You can see this when you’re connected again.") } else { ProgressView() } } else if items!.isEmpty { Footnote("Nothing happened to this task yet.") }
                    MoreButton(more: more)
                }
            }
        }
    }
}

struct TrashView: View {
    @Environment(\.tones) private var tones
    @Environment(\.open) private var open
    @Environment(Space.self) private var space
    @State private var loaded: [Trashed]?
    @State private var missing = false
    @State private var removed = Set<String>()
    @State private var emptying = false
    @State private var deleting: Trashed?

    var body: some View {
        let state = space.state, kept = "\(state.data.server.keepDeletedDays) \(state.data.server.keepDeletedDays == 1 ? "day" : "days")"
        // What was restored on this device may not have reached the server yet.
        let trash = loaded?.filter { state.task($0.id) == nil && !removed.contains($0.id) && !$0.tasks.isEmpty }
        let days = Dictionary(grouping: trash ?? []) { localDate(ms: $0.deletedAt) }
        PageList {
            if trash?.isEmpty == false { Footnote("Deleted tasks are kept for \(kept), along with their subtasks and comments.").listRowSeparator(.hidden) }
            ForEach(days.keys.sorted(by: >), id: \.self) { day in
                Section { ForEach(days[day]!) { row($0) } } header: { Heading(formatPastDay(day, today: state.today)) }
            }
        }
        .overlay {
            if trash?.isEmpty == true { ContentUnavailableView("The trash is empty", systemImage: "trash", description: Text("Tasks you delete are kept here for \(kept), so you can bring them back.")) }
            else if trash == nil, missing { ContentUnavailableView("Not available right now", systemImage: "wifi.slash", description: Text("The trash can be seen offline once you have opened this page before.")) }
            else if trash == nil { ProgressView() }
        }
        .loads("/trash", into: $loaded, missing: $missing)
        .refreshable { await space.synchronize() }
        .navigationTitle("Trash").navigationBarTitleDisplayMode(.inline)
        .toolbar { if trash?.isEmpty == false { ToolbarItem(placement: .primaryAction) { Button("Empty trash", role: .destructive) { emptying = true }.foregroundStyle(tones.danger) } } }
        .alert("Empty the trash?", isPresented: $emptying) {
            Button("Empty trash", role: .destructive) { remove("/trash", trash ?? []) }
            Button("Cancel", role: .cancel) {}
        } message: { Text("Everything in it is deleted for good, also what others deleted in projects you share. This can’t be undone.") }
        .alert("Delete for good?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }), presenting: deleting) { item in
            Button("Delete task", role: .destructive) { remove("/trash/\(item.id)", [item]) }
            Button("Cancel", role: .cancel) {}
        } message: { Text("“\($0.tasks[0].name)” can’t be brought back after this.") }
    }

    private func remove(_ path: String, _ items: [Trashed]) { Job { if await space.request("DELETE", path) != nil { withAnimation { removed.formUnion(items.map(\.id)) } } } }

    private func row(_ item: Trashed) -> some View {
        let task = item.tasks[0], below = item.tasks.count - 1
        return HStack {
            VStack(alignment: .leading, spacing: 2) {
                TaskName(task.content).strikethrough(task.isDone).lineLimit(2)
                Text([space.state.project(task.projectId)?.name, below > 0 ? "\(below) \(below == 1 ? "subtask" : "subtasks")" : nil].compactMap { $0 }.joined(separator: " · ")).type(.caption).foregroundStyle(tones.muted)
            }
            Spacer()
            Button("Restore") { withAnimation { space.restore(item.tasks) } }.type(.subheadline, .medium).foregroundStyle(.tint).buttonStyle(.borderless).accessibilityLabel("Restore \(task.name)")
        }
        .swipeActions { Button("Delete for good", systemImage: "trash") { deleting = item }.tint(.red) }
    }
}

/** A task that isn't part of the state, as it was completed before. */
struct CompletedTaskPage: View {
    @Environment(\.tones) private var tones
    @Environment(\.dismiss) private var dismiss
    @Environment(Space.self) private var space
    let id: String
    @State private var loaded: Task?
    @State private var missing = false
    @State private var comments: [Comment]?

    var body: some View {
        let state = space.state
        Group {
            if let task = loaded, task.isDone {
                PageForm {
                    Section {
                        TaskName(task.content).type(.title3, .semibold).textSelection(.enabled)
                        Text((["Completed \(moment(task.completedAt!))", state.project(task.projectId)?.name].compactMap { $0 } + task.labels.map { "@\($0)" }).joined(separator: " · ")).type(.footnote).foregroundStyle(tones.muted)
                        if !task.description.isEmpty { Prose(text: task.description) }
                    }
                    .listRowSeparator(.hidden)
                    Section {
                        Button("Reopen", systemImage: "arrow.uturn.backward") { space.reopen(task) }
                        Button("Delete", systemImage: "trash", role: .destructive) {
                            space.delete([task])
                            dismiss()
                        }
                        .foregroundStyle(tones.danger)
                    }
                    if let comments, !comments.isEmpty { Section("Comments") { ForEach(comments) { CommentRow(comment: $0) } } }
                    Section { TaskActivity(id: id) }
                }
                .loads("/tasks/\(id)/comments", into: $comments)
            } else if missing || loaded != nil { ContentUnavailableView("This task isn’t here", systemImage: "questionmark.circle", description: Text("It was deleted, or you have no access to it.")) } else { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity).background(tones.background.ignoresSafeArea())
        .loads("/tasks/\(id)", into: $loaded, missing: $missing)
        .navigationTitle("").navigationBarTitleDisplayMode(.inline)
    }
}
