import SwiftUI
import WobboCore

/** Where a new task goes, unless what is typed says otherwise. */
struct NewTask: Identifiable, Equatable {
    let id = UUID()
    var projectId: String?
    var sectionId: String?
    var parentId: String?
    var dueDate: String?
    var label: String?
    var assigneeId: String?
    var priority: Int?
    /** The task to put it above. */
    var before: String?
    /** To start with. A list becomes a task for every line. */
    var text = ""
}

/** What was typed but not added, to go on with later. */
private struct Draft: Codable {
    var text = "", about = "", pasted: [String] = []
    var ignored: [Span]?
    var schedule: Schedule?
    var priority: Int?
    /** The place that was chosen, and the page where it was started. */
    var chosen: Place?, from: Place?
    /** What was typed about the place by then. */
    var over: String?
    struct Place: Codable { var projectId: String?, sectionId: String?, dueDate: String?, label: String?, assigneeId: String? }
    var isEmpty: Bool { text.trimmed.isEmpty && about.trimmed.isEmpty && pasted.isEmpty }
}

struct QuickAddSheet: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @Environment(\.add) private var add
    /** Of the page where it is now. */
    let page: NewTask
    /** Of the page where it was started, for what was left. */
    @State private var new: NewTask
    @State private var text = ""
    @State private var about = ""
    /** Words that someone said mean nothing. */
    @State private var ignored: [Span] = []
    /** Chosen instead of typed. */
    @State private var chosen: (projectId: String, sectionId: String?)?
    /** What was typed about the place by then. What is chosen wins from that, until it's another one. */
    @State private var over = ""
    /** A text that was put back, in which nothing moved. */
    @State private var restored: String?
    /** As high as what is in it, to stay right above the keyboard. */
    @State private var height: CGFloat = 230
    @State private var schedule: Schedule?
    @State private var priority: Int?
    @State private var picking = false
    /** Whether what is kept is from here, when it started with a text. */
    @State private var isMine = false
    @State private var added = 0
    /** A list that was added last. */
    @State private var batch: [String] = []
    /** The last one, and where it went. */
    @State private var last: (id: String, place: String)?
    /** Until when the last one doesn’t show up. */
    @State private var hidden = ""
    /** A list, to become separate tasks. */
    @State private var pasted: [String] = []
    /** Lines that were too many. */
    @State private var left = 0
    @FocusState private var typing: Bool
    @Environment(\.scenePhase) private var phase
    @Environment(\.open) private var open

    init(new: NewTask) {
        page = new
        _new = State(initialValue: new)
    }

    private var state: Overview { space.state }
    private var place: String? { chosen?.projectId ?? new.projectId }
    private var parsed: Parsed { parse(text, context(ignored)) }
    private func context(_ ignored: [Span] = []) -> QuickContext { state.context(projectId: place, subtask: new.parentId != nil, ignored: ignored, link: space.linker) }

    var body: some View {
        let parsed = parsed
        // It scrolls when there isn't enough room, such as with large text.
        ScrollView { VStack(alignment: .leading, spacing: 12) {
            if !pasted.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("These are \(pasted.count) separate tasks").type(.headline)
                    ForEach(Array(pasted.prefix(4).enumerated()), id: \.offset) { Text("•  \($1)").lineLimit(1).foregroundStyle(tones.muted) }
                    if pasted.count > 4 { Footnote("and \(pasted.count - 4) more") }
                    if left > 0 { Footnote("The other \(left) don’t fit, so paste those after this.") }
                    Button("Make it one task") { (text, pasted) = (pasted.joined(separator: " "), []) }.type(.subheadline).padding(.top, 4)
                }
            } else { TextField(new.parentId == nil ? "Call mom tomorrow 17:00" : "New subtask", text: $text, axis: .vertical)
                .type(.title3).lineLimit(1...4).focused($typing).submitLabel(.done).accessibilityIdentifier("new-task")
                .onChange(of: text) { before, after in
                    if after == restored { return restored = nil }
                    ignored = moveIgnored(ignored, before: before, after: after)
                    let lines = after.count > before.count + 1 ? linesIn(after) : []
                    if !lines.isEmpty {
                        text = ""
                        return paste(lines)
                    }
                    // Return adds it, also in a field of several lines.
                    if after.contains("\n") {
                        text = after.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespaces)
                        save()
                    }
                }
            SuggestionChips(text: $text, parsed: parsed, ignored: ignored, projectId: parsed.projectId ?? place, isSubtask: new.parentId != nil, parent: new.parentId)
            }
            TextField("Description", text: $about, axis: .vertical).lineLimit(1...5).foregroundStyle(.secondary).continuesLists($about)
            MentionChips(text: $about, projectId: parsed.projectId ?? place ?? state.data.inbox?.id ?? "")
            if !parsed.matches.isEmpty { MatchChips(matches: parsed.matches) { ignored.append($0.span) } }
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    Button { picking = true } label: { Label(describe(parsed), systemImage: "calendar") }
                    if new.parentId == nil {
                        PlacePill(projectId: project(parsed), sectionId: section(parsed)) {
                            over = typedPlace(parsed)
                            chosen = ($0, $1)
                        }
                    }
                    PriorityMenu(value: priority ?? parsed.priority ?? new.priority ?? 4, showsValue: true) { priority = $0 }
                    // These end up in the text, where they can be taken out again.
                    if pasted.isEmpty {
                        let labels = state.labels.filter { !parsed.labels.contains($0) }, people = state.members(of: project(parsed) ?? "")
                        if !labels.isEmpty { Menu("Label", systemImage: "tag") { ForEach(labels, id: \.self) { label in Button("@\(label)") { write("@\(label)") } } } }
                        if people.count > 1 { Menu(people.first { $0.id == parsed.assigneeId ?? new.assigneeId }?.name ?? "Assign", systemImage: "person") { ForEach(people) { person in Button(person.name) { write("+\(person.name)") } } } }
                    }
                }
                .buttonStyle(.bordered).controlSize(.small)
            }
            .scrollIndicators(.hidden)
            HStack(spacing: 14) {
                Button(added > 0 && draft.isEmpty ? "Done" : "Cancel", action: cancel).accessibilityIdentifier("cancel-task")
                if added > 0 {
                    let text = Label("\(added == 1 ? "Added" : "\(added) added")\(last.map { $0.place } ?? "")\(hidden.isEmpty ? "" : ", hidden \(hidden)")", systemImage: "checkmark").type(.footnote).lineLimit(1)
                    if let last { Button { show(last.id) } label: { text }.accessibilityHint("Opens the task") } else { text.foregroundStyle(.secondary) }
                    if !batch.isEmpty {
                        Button("Undo") {
                            space.takeBack(batch)
                            added -= batch.count
                            batch = []
                        }.type(.footnote)
                    }
                }
                Spacer()
                Button(pasted.isEmpty ? "Add" : "Add \(pasted.count) tasks", action: save).buttonStyle(.borderedProminent).tint(tones.fill).foregroundStyle(isReady(parsed) ? tones.onAccent : tones.muted).disabled(!isReady(parsed)).accessibilityIdentifier("save-task")
            }
        }
        // Less below it, as the system leaves room there too.
        .padding([.horizontal, .top], 20).padding(.bottom, 6).fixedSize(horizontal: false, vertical: true)
        .onGeometryChange(for: CGFloat.self) { $0.size.height.rounded(.up) } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize).scrollIndicators(.hidden)
        .surface(tones)
        .frame(maxHeight: .infinity, alignment: .top).background(tones.background)
        // Only one, as the system picks the highest when there's a keyboard.
        .presentationDetents([.height(height)]).presentationDragIndicator(.visible)
        .onAppear {
            let lines = linesIn(new.text)
            if !lines.isEmpty { paste(lines) } else if !new.text.isEmpty { text = new.text } else if let data = UserDefaults.standard.data(forKey: draftKey), let draft = try? JSONDecoder().decode(Draft.self, from: data) { restore(draft) }
            typing = true
        }
        .onDisappear(perform: keep).onChange(of: phase) { if phase != .active { keep() } }
        .sheet(isPresented: $picking) { DateSheet(schedule: current(parsed)) { schedule = $0 } }
        .sensoryFeedback(.success, trigger: added)
    }

    /** What was chosen counts for more than what is typed. */
    private func current(_ parsed: Parsed) -> Schedule {
        if let schedule { return schedule }
        if parsed.dueDate != nil { return Schedule(dueDate: parsed.dueDate, dueTime: parsed.dueTime, recurrence: parsed.recurrence) }
        // One that waits isn’t for the day of the page it was added on.
        return Schedule(dueDate: parsed.waitUntil == nil && parsed.waitsFor == nil ? new.dueDate : nil)
    }

    private func describe(_ parsed: Parsed) -> String {
        let schedule = current(parsed)
        return schedule.dueDate == nil ? "No date" : state.describe(schedule)
    }

    private func isReady(_ parsed: Parsed) -> Bool { !pasted.isEmpty || !parsed.content.isEmpty }
    private func write(_ word: String) { text = "\(text.trimmed) \(word) ".trimmingCharacters(in: .newlines) }

    private var draftKey: String { "draft \(space.account.key) \(new.parentId ?? "")" }
    private var draft: Draft {
        Draft(
            text: text, about: about, pasted: pasted, ignored: ignored, schedule: schedule, priority: priority, chosen: chosen.map { .init(projectId: $0.projectId, sectionId: $0.sectionId) },
            from: .init(projectId: new.projectId, sectionId: new.sectionId, dueDate: new.dueDate, label: new.label, assigneeId: new.assigneeId), over: over
        )
    }

    /** With the day and places that still make sense. */
    private func restore(_ draft: Draft) {
        if draft.text != text { restored = draft.text }
        (text, about, pasted, ignored, schedule, priority) = (draft.text, draft.about, draft.pasted, draft.ignored ?? [], draft.schedule, draft.priority)
        func exists(_ place: Draft.Place) -> Bool { state.project(place.projectId) != nil && (place.sectionId == nil || state.section(place.sectionId) != nil) }
        // Someone pointed at the place for it.
        guard page.before == nil, page.parentId == nil else { return }
        if let place = draft.chosen, exists(place) { (chosen, over) = ((place.projectId!, place.sectionId), draft.over ?? "") }
        if let from = draft.from {
            (new.projectId, new.sectionId) = exists(from) ? (from.projectId, from.sectionId) : (nil, nil)
            (new.dueDate, new.label, new.assigneeId) = (from.dueDate.map { max($0, state.today) }, from.label, from.assigneeId)
        }
    }

    private func show(_ id: String) {
        dismiss()
        open(.task(id))
    }
    private func keep() {
        // Not over what was left before, which this isn't about.
        if !page.text.isEmpty, !isMine, draft.isEmpty || UserDefaults.standard.data(forKey: draftKey) != nil { return }
        isMine = !draft.isEmpty
        keep(draft)
    }
    private func keep(_ draft: Draft) { UserDefaults.standard.set(draft.isEmpty ? nil : try? JSONEncoder().encode(draft), forKey: draftKey) }

    /** Unlike swiping it away, this doesn't keep what was typed. */
    private func cancel() {
        let draft = draft
        if !draft.isEmpty {
            var again = page
            again.text = ""
            space.tell("Task not added") {
                keep(draft)
                add(again)
            }
        }
        clear()
        dismiss()
    }

    private func save() {
        var parsed = parsed
        guard isReady(parsed) else { return }
        var ids: [String] = []
        if pasted.isEmpty { ids = [space.addTask(input(parsed))] } else {
            ids = space.addTasks(pasted.map { line in
                parsed = parse(line, context())
                if parsed.content.isEmpty { parsed = parse("", context()) }
                return input(parsed) + (parsed.content.isEmpty ? ["content": .string(line)] : [:])
            })
        }
        hidden = ids.count == 1 ? state.describeWait(until: parsed.waitUntil, for: parsed.waitsFor) : ""
        if let before = new.before { space.placeBefore(ids, before) }
        // Ready for the next one.
        added += ids.count
        batch = ids.count > 1 ? ids : []
        last = nil
        if new.parentId == nil, ids.count == 1, let task = state.task(ids[0]) { last = (task.id, task.projectId == page.projectId ? "" : state.project(task.projectId).map { " to \($0.name)" } ?? "") }
        clear()
        typing = true
    }

    private func clear() {
        (text, about, ignored, pasted, schedule, priority, over) = ("", "", [], [], nil, nil, "")
        // What was left belongs to another page.
        if new.projectId != page.projectId || new.sectionId != page.sectionId || new.dueDate != page.dueDate || new.label != page.label || new.assigneeId != page.assigneeId { (new, chosen) = (page, nil) }
    }

    private func paste(_ lines: [String]) {
        pasted = Array(lines.prefix(mostLines))
        left = lines.count - pasted.count
    }

    private func typedPlace(_ parsed: Parsed) -> String { parsed.matches.filter { $0.kind == .project || $0.kind == .section }.map(\.text).joined(separator: " ") }
    private func isOver(_ parsed: Parsed) -> Bool { chosen != nil && typedPlace(parsed) == over }
    private func project(_ parsed: Parsed) -> String? { (isOver(parsed) ? nil : parsed.projectId) ?? place ?? state.data.inbox?.id }

    /** The section this was opened from only fits its own project. */
    private func section(_ parsed: Parsed) -> String? {
        if isOver(parsed) { return chosen?.sectionId }
        if parsed.projectId != nil || parsed.sectionId != nil { return parsed.sectionId }
        return chosen.map(\.sectionId) ?? new.sectionId
    }

    private func input(_ parsed: Parsed) -> Fields {
        var input = parsed.fields + current(parsed).fields
        input["content"] = .string(fitting(parsed.content))
        if let parent = new.parentId { input["parent_id"] = .string(parent) }
        if isOver(parsed) { (input["project_id"], input["section_id"]) = (nil, nil) }
        if input["project_id"] == nil, let place {
            input["project_id"] = .string(place)
            if input["section_id"] == nil { input["section_id"] = JSON(section(parsed)) }
        }
        if let level = priority ?? parsed.priority ?? new.priority { input["priority"] = JSON(level) }
        if let label = new.label, !parsed.labels.contains(label) { input["labels"] = JSON(parsed.labels + [label]) }
        // Everyone in the project can do it, others can't.
        if let assignee = new.assigneeId, input["assignee_id"] == nil, state.person(project(parsed) ?? "", assignee) != nil { input["assignee_id"] = .string(assignee) }
        if !about.isEmpty { input["description"] = .string(about) }
        return input
    }
}

private func + (a: Fields, b: Fields) -> Fields { a.merging(b) { $1 } }

/** Names of projects, tasks and such, for what is being typed. */
struct SuggestionChips: View {
    @Environment(Space.self) private var space
    @Binding var text: String
    let parsed: Parsed
    let ignored: [Span]
    let projectId: String?
    let isSubtask: Bool
    /** The task that is changed, or what a new one is part of. Those can't wait for each other. */
    var own: String?
    var parent: String?
    @State private var picking = false
    @State private var date = Date()

    var body: some View {
        let (length, all) = space.state.suggestions(for: text, parsed, ignored: ignored, projectId: projectId, subtask: isSubtask, own: own, parent: parent)
        Chips(all: all) { chosen in if let word = chosen.insert { insert(word, length) } else { picking = true } }
            .sheet(isPresented: $picking) {
                NavigationStack {
                    DatePicker("Day", selection: $date, in: toDate(day(space.state.today, plus: 1))..., displayedComponents: .date).datePickerStyle(.graphical).padding(.horizontal)
                        .frame(maxHeight: .infinity, alignment: .top)
                        .navigationTitle("Hide until").navigationBarTitleDisplayMode(.inline)
                        .toolbar {
                            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { picking = false } }
                            ToolbarItem(placement: .confirmationAction) {
                                Button("Done") {
                                    insert(" \(localDate(date)) ", length)
                                    picking = false
                                }
                            }
                        }
                }
                .presentationDetents([.medium])
                .onAppear { date = toDate(day(space.state.today, plus: 1)) }
            }
    }

    private func insert(_ word: String, _ length: Int) {
        let whole = text as NSString
        text = whole.substring(to: max(0, whole.length - length)) + word
    }
}

/** What was understood. A tap makes it text again. */
struct MatchChips: View {
    let matches: [QuickMatch]
    let ignore: (QuickMatch) -> Void

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                ForEach(matches) { match in
                    Button { ignore(match) } label: {
                        HStack(spacing: 5) {
                            Image(icon: icon(match.kind))
                            Text(match.text)
                            Image(systemName: "xmark").imageScale(.small).opacity(0.6)
                        }
                        .type(.footnote).padding(.horizontal, 10).padding(.vertical, 6).background(.tint.opacity(0.14), in: .capsule)
                    }
                    .accessibilityLabel("\(match.text), use as text instead")
                }
            }
        }
        .scrollIndicators(.hidden)
    }

    private func icon(_ kind: QuickMatch.Kind) -> String {
        switch kind {
        case .wait: waitIcon
        case .repeat: "repeat"
        case .date: "calendar"
        case .time: "clock"
        case .priority: "flag"
        case .project: "list.bullet"
        case .section: "rectangle.split.1x2"
        case .label: "tag"
        case .person: "person"
        case .task: "checkmark.circle"
        }
    }
}

struct PlacePill: View {
    @Environment(Space.self) private var space
    let projectId: String?
    let sectionId: String?
    let pick: (String, String?) -> Void
    @State private var picking = false

    var body: some View {
        let project = space.state.project(projectId)
        Button { picking = true } label: {
            Label([project?.name ?? "Project", space.state.section(sectionId)?.name].compactMap { $0 }.joined(separator: " / "), systemImage: project?.isInbox == false ? "list.bullet" : "tray")
        }
        .accessibilityIdentifier("place").sheet(isPresented: $picking) { PlaceSheet(projectId: projectId, sectionId: sectionId, pick: pick) }
    }
}

/** Pick a day, a time and how it repeats, or type that. */
struct DateSheet: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @State var schedule: Schedule
    let done: (Schedule) -> Void
    @State private var typed = ""

    private let before: Schedule

    init(schedule: Schedule, done: @escaping (Schedule) -> Void) {
        before = schedule
        _schedule = State(initialValue: schedule)
        self.done = done
    }

    var body: some View {
        let today = space.state.today
        NavigationStack {
            PageForm {
                Section {
                    TextField("Every friday 9:00", text: $typed).autocorrectionDisabled().submitLabel(.done).onSubmit { if result != before { finish(result) } }.accessibilityIdentifier("typed-date")
                    if !typed.isEmpty {
                        let result = result
                        if result == schedule { Text("No date in this").foregroundStyle(.secondary) } else {
                            Button { finish(result) } label: {
                                Label([space.state.describe(result), result.recurrence.map(describeRule)].compactMap { $0 }.joined(separator: ", "), systemImage: "calendar")
                            }
                        }
                    }
                }
                Section {
                    ForEach(QuickDay.due(today)) { quick($0) }
                    Button("No date", systemImage: "calendar.badge.minus", role: .destructive) { finish(Schedule()) }.foregroundStyle(tones.danger)
                }
                Section {
                    DatePicker("Day", selection: Binding(get: { toDate(schedule.dueDate ?? today) }, set: {
                        let date = localDate($0)
                        schedule.dueDate = date
                        // An end before that is over, or it would be done after once.
                        if let rule = schedule.recurrence, let end = endOf(rule), end < date { schedule.recurrence = withEnd(rule, nil) }
                    }), displayedComponents: .date)
                        .datePickerStyle(.graphical)
                    if let date = schedule.dueDate {
                        let count = space.state.open.count { $0.dueDate == date && !$0.isFlexible && ($0.assigneeId == nil || $0.assigneeId == space.state.me) }
                        if count > 0 { Footnote("\(count == 1 ? "1 task is" : "\(count) tasks are") on this day.") }
                    }
                    Toggle("Time", isOn: Binding(get: { schedule.dueTime != nil }, set: { on in
                        schedule.dueTime = on ? "09:00" : nil
                        if on { schedule.dueDate = schedule.dueDate ?? today }
                    }))
                    if let time = schedule.dueTime {
                        DatePicker("At", selection: Binding(get: { toDate(today, time) }, set: { schedule.dueTime = localTime($0) }), displayedComponents: .hourAndMinute)
                    }
                    Picker("Repeat", selection: Binding(get: { schedule.recurrence }, set: { rule in
                        // Until the same day as before.
                        schedule.recurrence = rule.map { new in endOf(new) != nil ? new : withEnd(new, schedule.recurrence.flatMap(endOf)) }
                        if rule != nil { schedule.dueDate = schedule.dueDate ?? today }
                    })) {
                        Text("Never").tag(String?.none)
                        ForEach(rules, id: \.self) { Text(describeRule($0).capitalizedFirst).tag(Optional($0)) }
                    }
                    if let rule = schedule.recurrence {
                        let end = endOf(rule), first = schedule.dueDate ?? today
                        Toggle("Ends", isOn: Binding(get: { end != nil }, set: { schedule.recurrence = withEnd(rule, $0 ? day(first, plus: 30) : nil) }))
                        if let end { DatePicker("Last day", selection: Binding(get: { toDate(end) }, set: { schedule.recurrence = withEnd(rule, localDate($0)) }), in: toDate(first)..., displayedComponents: .date) }
                        let isFlexible = rule.contains("FLEX=1")
                        if isFlexible || (space.state.settings.uses(.chores) && flexibleRule(rule) != nil) {
                            Toggle(isOn: Binding(get: { isFlexible }, set: { schedule.recurrence = $0 ? flexibleRule(rule) : strictRule(rule) })) {
                                Text("Roughly")
                                if isFlexible { Text("Shows up in Today when it’s about time, and is never overdue. Doing it starts over from that day.") }
                            }
                        }
                    }
                }
            }
            .navigationTitle("Date").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Done") {
                    // Several tasks can differ, which looks like no date at all.
                    let schedule = typed.isEmpty ? schedule : result
                    if schedule == before { dismiss() } else { finish(schedule) }
                } }
            }
        }
        .presentationDetents([.large])
    }

    private var result: Schedule { reschedule(schedule, parseDate(typed, space.state.context(projectId: nil)), today: space.state.today) }

    /** What is usual for the day, and what it has now. */
    private var rules: [String] {
        let usual = usualRules(schedule.dueDate ?? space.state.today)
        return usual + [schedule.recurrence].compactMap { $0 }.filter { !usual.contains($0) }
    }

    private func quick(_ day: QuickDay) -> some View {
        Button { finish(Schedule(dueDate: day.date, dueTime: schedule.dueTime, recurrence: schedule.recurrence)) } label: { QuickRow(day: day) }
    }

    private func finish(_ schedule: Schedule) {
        done(schedule)
        dismiss()
    }
}

struct QuickRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let day: QuickDay
    var body: some View {
        let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading)) : AnyLayout(HStackLayout())
        layout {
            Label(day.name, systemImage: day.icon).frame(maxWidth: .infinity, alignment: .leading)
            Text("\(show(day.date, .dateTime.weekday(.abbreviated))) \(shortDate(day.date))").foregroundStyle(.secondary)
        }
    }
}

extension String {
    var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}
