import SwiftUI
import WobboCore

struct TaskView: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let id: String
    /** What it was, to show while the page closes after completing it. */
    @State private var last: Task?

    var body: some View {
        let task = space.state.task(id)
        content(task).onChange(of: task, initial: true) { before, now in
            last = now ?? before ?? last
            if now == nil, last != nil {
                Job {
                    try? await Job.sleep(for: .milliseconds(900))
                    if space.state.task(id) == nil { last = nil }
                }
            }
        }
    }

    @ViewBuilder private func content(_ task: Task?) -> some View {
        if let task = task ?? last { TaskPage(task: task).id(id).environment(\.tones, tones.tinted(space.state.look(of: task.projectId)?.tint)) }
        else { CompletedTaskPage(id: id).id(id) }
    }
}

/** What a task waits for. Opens the other task, or changes how long it waits. */
private struct WaitNote: View {
    @Environment(\.tones) private var tones
    @Environment(\.theme) private var theme
    @Environment(\.open) private var open
    @Environment(Space.self) private var space
    let task: Task
    let change: () -> Void

    var body: some View {
        let state = space.state, other = state.blocker(of: task), isElsewhere = state.waitsElsewhere(task), until = task.waitUntil.flatMap { $0 > state.today ? inText($0, today: state.today) : nil }
        Button { if let other { open(.task(other.id)) } else { change() } } label: {
            HStack(spacing: 12) {
                Image(icon: waitIcon).foregroundStyle(tones.accent).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 3) {
                    if let other {
                        Text("Waiting for").type(.footnote).foregroundStyle(tones.muted)
                        Text(other.name).type(.body, .semibold).lineLimit(3)
                    } else if isElsewhere { Text("Waiting for a task in another project that you don’t have access to") }
                    if let until { Text("\(other != nil || isElsewhere ? "And until" : "Waiting until") \(until)") }
                    else if other == nil, !isElsewhere { Text("Waiting along with the task that this is part of") }
                }
                .foregroundStyle(tones.text).multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                if other != nil { Image(systemName: "chevron.right").type(.footnote, .semibold).foregroundStyle(tones.muted).accessibilityHidden(true) }
            }
            .padding(13).background(tones.accentSoft, in: .rect(cornerRadius: 12 * theme.round)).contentShape(Rectangle())
        }
        .buttonStyle(.plain).accessibilityElement(children: .combine).accessibilityIdentifier("waits")
    }
}

private struct TaskPage: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @Environment(\.open) private var open
    @Environment(\.add) private var add
    @Environment(\.scenePhase) private var phase
    @Environment(\.replace) private var replace
    let task: Task
    @State private var name = ""
    /** The tasks that the name has links to. Those are `&` and their name in the field. */
    @State private var refs: [Task] = []
    /** Changing a name that has more than text in it. */
    @State private var renaming = false
    /** Words that were there before typing, or that someone said mean nothing. */
    @State private var ignored: [Span] = []
    @State private var about = ""
    /** What both were when they were shown. Only what someone typed is saved, or it takes back what others did. */
    @State private var shown = (name: "", about: "")
    /** Changing the description, instead of reading it. */
    @State private var writing = false
    @State private var comment = ""
    /** To scroll to what was just sent. */
    @State private var isSent = false
    @State private var sheet: TaskSheet?
    @State private var editing: Comment?
    /** The comment to delete. */
    @State private var removing: Comment?
    @FocusState private var focus: Field?

    private enum Field { case name, about, comment }
    private var state: Overview { space.state }
    /** What it is by now, as saving happens at any moment. */
    private var latest: Task { state.task(task.id) ?? task }
    private func understood(_ text: String) -> Parsed { parse(text, state.context(projectId: task.projectId, subtask: task.parentId != nil, ignored: ignored, own: latest, refs: refs, link: space.linker)) }

    var body: some View {
        ScrollViewReader { scroll in
            page.onChange(of: state.comments(on: task.id).last?.id) { _, id in
                guard isSent, let id else { return }
                isSent = false
                withAnimation { scroll.scrollTo(id, anchor: .bottom) }
            }
        }
    }

    private var page: some View {
        PageForm {
            Section {
                let above = state.above(task)
                if let parent = above.last { Button(above.map(\.name).joined(separator: " › "), systemImage: "arrow.turn.left.up") { open(.task(parent.id)) }.type(.footnote).lineLimit(1) }
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    CheckButton(style: .title3, task: task, done: task.isDone, toggle: toggle)
                    if focus != .name, !renaming, hasMarks(task.content) {
                        // Tapping a link opens it, and there may be nothing else to tap.
                        TaskName(task.content).type(.title3, .semibold).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle()).onTapGesture { renaming = true }
                            .accessibilityAction(named: "Edit name") { renaming = true }
                        if hasLinks(task.content) { Button("Edit name", systemImage: "pencil") { renaming = true }.labelStyle(.iconOnly).buttonStyle(.borderless).foregroundStyle(tones.muted) }
                    } else { TextField("Name", text: $name, axis: .vertical).type(.title3, .semibold).focused($focus, equals: .name).submitLabel(.done).accessibilityIdentifier("name")
                        .onChange(of: name) { before, after in
                            guard focus == .name else { return }
                            ignored = moveIgnored(ignored, before: before, after: after)
                            if after.contains("\n") {
                                name = after.replacingOccurrences(of: "\n", with: "")
                                focus = nil
                            }
                        }
                        .onAppear { if renaming { focus = .name } }
                    }
                }
                if focus == .name {
                    let parsed = understood(name), matches = parsed.matches
                    SuggestionChips(text: $name, parsed: parsed, ignored: ignored, projectId: parsed.projectId ?? task.projectId, isSubtask: task.parentId != nil, own: task.id)
                    if !matches.isEmpty { MatchChips(matches: matches) { ignored.append($0.span) } }
                }
                if !task.isDone, state.isWaiting(task) { WaitNote(task: task) { edit(.wait) }.padding(.vertical, 4) }
                // Shown as it's meant, until someone wants to change it.
                if focus != .about, !about.isEmpty, !writing {
                    Prose(text: about) { line in
                        about = toggleBox(about, line: line)
                        saveAbout()
                    }
                    .contentShape(Rectangle()).onTapGesture { writing = true }
                    .accessibilityElement(children: .contain).accessibilityAction(named: "Edit description") { writing = true }
                } else {
                    TextField("Description", text: $about, axis: .vertical).focused($focus, equals: .about).accessibilityIdentifier("description")
                        .continuesLists($about)
                        .onAppear { if writing { focus = .about } }
                    if focus == .about { MentionChips(text: $about, projectId: task.projectId, own: task.id) }
                }
            }
            .listRowSeparator(.hidden)
            Section { properties }
            held
            subtasks
            comments
            Section { TaskActivity(id: task.id) }
            Section {} footer: {
                let guest = task.guestName.map { $0.isEmpty ? " by a guest" : " by \($0), a guest" }
                let author = guest ?? (state.isShared(task.projectId) ? state.person(task.projectId, task.createdBy).map { " by \($0.name)" } : nil)
                Footnote("Added \(moment(task.createdAt))\(author ?? "")")
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .navigationBarTitleDisplayMode(.inline).navigationTitle("")
        .toolbar {
            if focus == .name || focus == .about { ToolbarItem(placement: .confirmationAction) { Button("Done") { focus = nil } } }
            else {
                let previous = Trail.neighbor(of: task.id, -1, state), next = Trail.neighbor(of: task.id, 1, state)
                if previous != nil || next != nil {
                    ToolbarItemGroup(placement: .primaryAction) {
                        Button("Previous task", systemImage: "chevron.up") { go(to: previous) }.disabled(previous == nil)
                        Button("Next task", systemImage: "chevron.down") { go(to: next) }.disabled(next == nil)
                    }
                }
                ToolbarItem(placement: .primaryAction) {
                    Menu("Task actions", systemImage: "ellipsis") {
                        Button("Go to project", systemImage: "list.bullet") { open(.project(task.projectId)) }
                        TaskMenuItems(task: latest, ask: edit) { dismiss() }
                    }
                }
            }
        }
        .toolbar(.hidden, for: .tabBar)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            // There is no room for both with a keyboard. Taking it away would also take the focus from the other one.
            let isHidden = focus == .name || focus == .about
            commentField.frame(height: isHidden ? 0 : nil, alignment: .top).opacity(isHidden ? 0 : 1).allowsHitTesting(!isHidden).accessibilityHidden(isHidden)
        }
        .sheets($sheet, for: [latest])
        .sheet(item: $editing) { comment in TextSheet(title: "Edit comment", text: comment.content, about: latest) { space.updateComment(latest, comment.id, $0) } }
        .alert("Delete this comment?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), presenting: removing) { comment in
            Button("Delete comment", role: .destructive) { space.deleteComment(latest, comment.id) }
            Button("Cancel", role: .cancel) {}
        } message: { Text(plainOf($0.content).prefix(200)) }
        .onAppear(perform: show)
        .onChange(of: comment) { Drafts.keep(comment, Drafts.comment(space, task.id)) }
        // Follow edits by others, but not while typing.
        .onChange(of: space.typed(task.content).text) { if focus != .name { showName() } }
        .onChange(of: task.description) { if focus != .about { showAbout() } }
        .onChange(of: focus) { before, _ in
            if before == .name {
                renaming = false
                saveName()
            }
            if before == .about {
                saveAbout()
                writing = false
            }
        }
        .onChange(of: phase) { if phase != .active { save() } }
        .onDisappear(perform: save)
        .task(id: task.commentCount) { await space.loadComments(task.id) }
        .onChange(of: space.state.data.unread.contains(task.id), initial: true) { space.readNotices(of: task.id) }
    }

    // What is typed is saved once someone goes on to something else.

    private func show() {
        showAbout()
        if comment.isEmpty { comment = Drafts.text(Drafts.comment(space, task.id)) }
        showName()
    }

    private func showName() {
        let now = latest
        (name, refs) = space.typed(now.content)
        shown.name = name
        ignored = recognized(name, state.context(projectId: now.projectId, subtask: now.parentId != nil, own: now, refs: refs))
    }

    private func showAbout() {
        about = latest.description
        shown.about = about
    }

    private func save() {
        saveName()
        saveAbout()
    }

    private func saveName() {
        let now = latest
        guard state.task(task.id) != nil else { return }
        if name == shown.name || name == space.typed(now.content).text { return showName() }
        let found = understood(name), content = fitting(found.content), kinds = Set(found.matches.map(\.kind))
        var input: Fields = [:]
        // Typing only details, over the name, keeps the name.
        if !content.isEmpty, content != now.content { input["content"] = .string(content) }
        if !kinds.isDisjoint(with: [.date, .time, .repeat]) { input.merge(reschedule(now.schedule, found, today: state.today).fields) { $1 } }
        if let priority = found.priority { input["priority"] = JSON(priority) }
        if !found.labels.isEmpty { input["labels"] = JSON(now.labels + found.labels.filter { !now.labels.contains($0) }) }
        if let project = found.projectId, project != now.projectId { input.merge(["project_id": .string(project), "section_id": JSON(found.sectionId)]) { $1 } }
        else if let section = found.sectionId { input["section_id"] = .string(section) }
        if let person = found.assigneeId { input["assignee_id"] = .string(person) }
        if let until = found.waitUntil { input["wait_until"] = .string(until) }
        if let other = found.waitsFor { input["waits_for"] = .string(other) }
        let wait = state.describeWait(until: found.waitUntil, for: found.waitsFor)
        if !wait.isEmpty { space.update([now], done: "hidden \(wait)", input) } else if !input.isEmpty { space.update(now, input) }
        showName()
    }

    private func saveAbout() {
        let text = about.trimmingCharacters(in: .whitespacesAndNewlines)
        guard state.task(task.id) != nil else { return }
        if about != shown.about, text != latest.description { space.update(latest, ["description": .string(text)]) }
        showAbout()
    }

    private func toggle() {
        save()
        let task = latest
        if task.isDone { return space.reopen(task) }
        space.complete(task)
        // One that repeats has a next time, and subtasks are part of something.
        if latest.isDone, task.parentId == nil {
            Job {
                try? await Job.sleep(for: .milliseconds(450))
                if state.task(task.id)?.isDone != false { dismiss() }
            }
        }
    }

    private func go(to other: String?) {
        guard let other else { return }
        Trail.go(from: task.id, to: other)
        replace(.task(other))
    }

    // Its details.

    @ViewBuilder private var properties: some View {
        let today = state.today
        Button { edit(.place) } label: {
            row("Project") { ProjectMark(project: state.project(task.projectId)) } content: {
                Text([state.project(task.projectId)?.name, state.section(task.sectionId)?.name].compactMap { $0 }.joined(separator: " / "))
            }
        }
        Button { edit(.date) } label: {
            row("Date") { Image(systemName: "calendar") } content: {
                if task.dueDate == nil { Text("Add date").foregroundStyle(tones.muted) } else {
                    Text(state.describe(task.schedule)).foregroundStyle(!task.isDone && isOverdue(task, today: today) ? tones.overdue : !task.isDone && !task.isFlexible && task.dueDate == today ? tones.today : tones.text)
                    if let rule = task.recurrence { Text(describeRule(rule).capitalizedFirst).type(.caption).foregroundStyle(tones.muted) }
                    if task.isFlexible, !task.isDone { Text(describeRipeness(task, today: today)).type(.caption).foregroundStyle(tones.muted) }
                }
            }
        }
        .accessibilityIdentifier("date")
        Menu {
            Picker("Priority", selection: Binding(get: { task.priority }, set: { space.update(latest, ["priority": JSON($0)]) })) { ForEach(1...4, id: \.self) { Text(priorityNames[$0]) } }
        } label: {
            row("Priority") { Image(systemName: task.priority < 4 ? "flag.fill" : "flag").foregroundStyle(tones.priority(task.priority)) } content: {
                Text(task.priority < 4 ? priorityNames[task.priority] : "Add priority").foregroundStyle(task.priority < 4 ? tones.text : tones.muted)
            }
        }
        Button { edit(.labels) } label: {
            row("Labels") { Image(systemName: "tag") } content: {
                if task.labels.isEmpty { Text("Add labels").foregroundStyle(tones.muted) } else { HStack(spacing: 8) { ForEach(task.labels, id: \.self) { Text("@\($0)").foregroundStyle(tones.label($0, state)).lineLimit(1) } } }
            }
        }
        if state.isShared(task.projectId) {
            let person = state.person(task.projectId, task.assigneeId), next = nextTurn(task, members: state.members(of: task.projectId))
            Menu {
                PersonMenu(task: latest, ask: edit)
            } label: {
                row(next == nil ? "Assignee" : "Turn") { Image(systemName: "person") } content: {
                    Text(person?.name ?? "Assign").foregroundStyle(person == nil ? tones.muted : tones.text)
                    if let next { Text("then \(next.name)").type(.caption).foregroundStyle(tones.muted) }
                }
            }
        }
        let wait = state.describeWait(until: task.waitUntil, for: task.waitsFor)
        if !task.isDone, !wait.isEmpty {
            Button { edit(.wait) } label: { row("Waiting") { Image(icon: waitIcon) } content: { Text("Waiting \(wait)") } }
        }
    }

    /** What was typed in the name counts for what opens. */
    private func edit(_ which: TaskSheet) {
        save()
        focus = nil
        sheet = which
    }

    /** Of icons, which grow along with the text. */
    @ScaledMetric(relativeTo: .body) private var iconWidth = 24
    private func row(_ name: String, @ViewBuilder icon: () -> some View, @ViewBuilder content: () -> some View) -> some View {
        HStack(spacing: 12) {
            icon().frame(width: iconWidth).foregroundStyle(tones.muted).accessibilityLabel(name)
            VStack(alignment: .leading, spacing: 2) { content() }.foregroundStyle(tones.text).multilineTextAlignment(.leading)
            Spacer(minLength: 0)
        }
        .contentShape(Rectangle()).accessibilityElement(children: .combine)
    }

    /** What it holds up. */
    @ViewBuilder private var held: some View {
        let all = state.waiting(for: task.id)
        if !all.isEmpty {
            Section("Waiting for this") {
                ForEach(all) { other in
                    Button { open(.task(other.id)) } label: { Label { Text(other.name).foregroundStyle(tones.text) } icon: { Image(icon: waitIcon).foregroundStyle(tones.muted) } }
                }
            }
        }
    }

    @ViewBuilder private var subtasks: some View {
        let all = state.subtasks(of: task.id), level = state.above(task).count + 1
        if !all.isEmpty || level < maxLevels {
            Section {
                TaskRows(tasks: all, showProject: false, canMove: true, isGrouped: true)
                if level < maxLevels { Button("Add subtask", systemImage: "plus") { add(NewTask(projectId: task.projectId, parentId: task.id)) }.foregroundStyle(.tint) }
            } header: { if !all.isEmpty { Text("Subtasks \(all.count(where: \.isDone))/\(all.count)") } }
        }
    }

    @ViewBuilder private var comments: some View {
        let all = state.comments(on: task.id)
        if !all.isEmpty {
            Section("Comments") {
                ForEach(all) { comment in
                    CommentRow(comment: comment)
                        .swipeActions {
                            if comment.userId == state.me {
                                Button("Delete", systemImage: "trash") { removing = comment }.tint(.red)
                                Button("Edit", systemImage: "pencil") { editing = comment }.tint(.orange)
                            }
                        }
                        .contextMenu {
                            Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = comment.content }
                            if comment.userId == state.me {
                                Button("Edit", systemImage: "pencil") { editing = comment }
                                Button("Delete", systemImage: "trash", role: .destructive) { removing = comment }
                            }
                        }
                }
            }
        }
    }

    private var commentField: some View {
        VStack(alignment: .leading, spacing: 8) { if focus == .comment { MentionChips(text: $comment, projectId: task.projectId, own: task.id) }; HStack(alignment: .bottom) {
            TextField("Comment", text: $comment, axis: .vertical).lineLimit(1...5).focused($focus, equals: .comment).accessibilityIdentifier("comment")
                .padding(.horizontal, 14).padding(.vertical, 9).background(tones.hover, in: .rect(cornerRadius: 20))
            if !comment.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Button("Send", systemImage: "arrow.up.circle.fill") {
                    isSent = true
                    space.addComment(task, comment.trimmingCharacters(in: .whitespacesAndNewlines))
                    comment = ""
                    focus = nil
                }
                .labelStyle(.iconOnly).type(.title)
            }
        } }
        .padding(.horizontal).padding(.vertical, 8).background(tones.around.background)
    }
}

/** Hide tasks until a day, or one until another task is done. */
struct WaitSheet: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let tasks: [Task]
    var done: () -> Void = {}
    @State private var date = Date()
    @State private var typed = ""
    /** Whether to choose from a calendar. */
    @State private var picking = false

    var body: some View {
        let state = space.state, today = state.today, single = tasks.count == 1 ? state.task(tasks[0].id) : nil, query = typed.trimmingCharacters(in: .whitespaces)
        let understood = query.isEmpty ? nil : parseDate(query, state.context(projectId: nil)).dueDate.flatMap { $0 > today ? $0 : nil }
        let days = QuickDay.wait(today).filter { query.isEmpty || $0.name.localizedStandardContains(query) }
        let found = single.map { state.suggestWaits(query, projectId: $0.projectId, for: $0.id) }, others = found?.tasks.filter { $0.id != single?.waitsFor } ?? []
        NavigationStack {
            PageForm {
                if let single { current(single, state) }
                else if tasks.contains(where: { state.task($0.id).map { $0.waitsFor != nil || ($0.waitUntil ?? "") > today } ?? false }) {
                    Section { Button("Don’t wait", role: .destructive) { finish(nil) }.foregroundStyle(tones.danger) }
                }
                Section {
                    TextField(single == nil ? "Type a date" : "Type a date or find a task", text: $typed).autocorrectionDisabled().submitLabel(.done).onSubmit {
                        if let date = understood ?? (query.isEmpty ? nil : days.first?.date) { finish(date) } else if !query.isEmpty, let single, let other = others.first { wait(single, for: other) }
                    }
                    if let understood { Button(formatDate(understood, today: today)) { finish(understood) } } else { ForEach(days) { each in Button { finish(each.date) } label: { QuickRow(day: each) } } }
                    if query.isEmpty {
                        Button { withAnimation { picking.toggle() } } label: { Label("Another day", systemImage: "calendar.badge.plus") }
                        if picking {
                            DatePicker("Day", selection: $date, in: toDate(day(today, plus: 1))..., displayedComponents: .date).datePickerStyle(.graphical)
                            Button("Hide until \(inText(localDate(date), today: today))") { finish(localDate(date)) }
                        }
                    }
                    if let found, understood == nil, days.isEmpty, found.tasks.isEmpty { Footnote("Nothing found. Try “friday” or “in 2 weeks”.") }
                } footer: { if query.isEmpty { Footnote("It stays out of your lists until then. You can find it under Waiting.") } }
                if let single, !others.isEmpty {
                    Section {
                        ForEach(others) { other in
                            Button { wait(single, for: other) } label: {
                                HStack {
                                    Label(other.name, systemImage: "checkmark.circle").foregroundStyle(tones.text)
                                    Spacer(minLength: 8)
                                    if let place = state.place(of: other, besides: single.projectId) { Text(place).type(.footnote).foregroundStyle(tones.muted).lineLimit(1) }
                                }
                            }
                        }
                    } header: { Text("Until this is done") } footer: { if let found, found.more > 0 { Footnote("And \(found.more) more. Type to find them.") } }
                }
            }
            .navigationTitle(tasks.count == 1 ? "Hide until" : "Hide \(tasks.count) tasks until").navigationBarTitleDisplayMode(.inline)
            .onAppear { date = toDate(max(tasks.first?.waitUntil ?? "", day(today, plus: 1))) }
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
    }

    /** What it waits for now. It can be both, which end one by one. */
    @ViewBuilder private func current(_ task: Task, _ state: Overview) -> some View {
        let until = task.waitUntil.flatMap { $0 > state.today ? $0 : nil }, other = state.blocker(of: task)
        if until != nil || other != nil || state.waitsElsewhere(task) {
            Section("Waits until") {
                if let until { row(formatDate(until, today: state.today)) { stop(task, "wait_until") } }
                if let other { row("“\(other.name)” is done") { stop(task, "waits_for") } } else if state.waitsElsewhere(task) { row("A task in another project is done") { stop(task, "waits_for") } }
            }
        }
    }
    private func row(_ text: String, stop: @escaping () -> Void) -> some View {
        HStack {
            Label { Text(text) } icon: { Image(icon: waitIcon) }
            Spacer(minLength: 8)
            Button("Stop waiting", action: stop).accessibilityLabel("Stop waiting until \(text)").buttonStyle(.borderless).foregroundStyle(.tint).type(.subheadline)
        }
    }

    private func stop(_ task: Task, _ what: String) {
        space.stopWaiting(task, for: what)
        close()
    }
    private func wait(_ task: Task, for other: Task) {
        space.wait(task, for: other)
        close()
    }
    private func finish(_ until: String?) {
        space.wait(tasks.compactMap { space.state.task($0.id) }, until: until)
        close()
    }
    private func close() {
        dismiss()
        done()
    }
}

/** Pick labels. For several tasks, these are the ones that all of them have. */
struct LabelSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let tasks: [Task]
    var done: () -> Void = {}
    @State private var chosen: [String] = []
    @State private var typed = ""

    /** As others can change them while this is open. */
    @State private var before: [String] = []
    /** The server takes no spaces in them. */
    private var new: String { typed.split(whereSeparator: \.isWhitespace).joined(separator: "-").replacingOccurrences(of: "@", with: "") }

    var body: some View {
        NavigationStack {
            PageForm {
                TextField("Find or add a label", text: $typed).textInputAutocapitalization(.never).autocorrectionDisabled().submitLabel(.done).onSubmit(create)
                let all = space.state.labels + chosen.filter { !space.state.labels.contains($0) }
                if !new.isEmpty, !all.contains(new) { Button("Add @\(new)", systemImage: "plus", action: create) }
                ForEach(all.filter { new.isEmpty || $0.localizedStandardContains(new) }, id: \.self) { label in
                    Button { toggle(label) } label: {
                        HStack {
                            Text("@\(label)").foregroundStyle(.primary)
                            Spacer()
                            if chosen.contains(label) { Image(systemName: "checkmark").foregroundStyle(.tint) }
                        }
                    }
                    .accessibilityAddTraits(chosen.contains(label) ? .isSelected : [])
                }
            }
            .navigationTitle("Labels").navigationBarTitleDisplayMode(.inline)
            .onAppear {
                before = (tasks.first?.labels ?? []).filter { label in tasks.allSatisfy { $0.labels.contains(label) } }
                chosen = before
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        // One that was typed counts too.
                        create()
                        if chosen != before { space.changeLabels(tasks, add: chosen.filter { !before.contains($0) }, remove: before.filter { !chosen.contains($0) }) }
                        dismiss()
                        done()
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func toggle(_ label: String) { if let index = chosen.firstIndex(of: label) { chosen.remove(at: index) } else { chosen.append(label) } }
    private func create() {
        guard !new.isEmpty else { return }
        if !chosen.contains(new) { chosen.append(new) }
        typed = ""
    }
}
