import SwiftUI
import WobboCore

/** Where a new task goes, unless what is typed says otherwise. */
struct NewTask: Identifiable {
    let id = UUID()
    var projectId: String?
    var sectionId: String?
    var parentId: String?
    var dueDate: String?
    var label: String?
    /** The task to put it above. */
    var before: String?
    /** To start with. A list becomes a task for every line. */
    var text = ""
}

/** What was typed but not added, to go on with later. */
private struct Draft: Codable {
    var text = "", about = "", pasted: [String] = []
    var isEmpty: Bool { text.trimmed.isEmpty && about.trimmed.isEmpty && pasted.isEmpty }
}

struct QuickAddSheet: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @Environment(\.add) private var add
    let new: NewTask
    @State private var text = ""
    @State private var about = ""
    /** Words that someone said mean nothing. */
    @State private var ignored: [Span] = []
    /** Chosen instead of typed. */
    @State private var chosen: (projectId: String, sectionId: String?)?
    /** As high as what is in it, to stay right above the keyboard. */
    @State private var height: CGFloat = 230
    @State private var schedule: Schedule?
    @State private var priority: Int?
    @State private var picking = false
    @State private var added = 0
    /** A list, to become separate tasks. */
    @State private var pasted: [String] = []
    @FocusState private var typing: Bool
    @Environment(\.scenePhase) private var phase

    private var state: Overview { space.state }
    private var place: String? { chosen?.projectId ?? new.projectId }
    private var parsed: Parsed { parse(text, state.context(projectId: place, subtask: new.parentId != nil, ignored: ignored)) }

    var body: some View {
        let parsed = parsed
        VStack(alignment: .leading, spacing: 12) {
            if !pasted.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("These are \(pasted.count) separate tasks").type(.headline)
                    ForEach(Array(pasted.prefix(4).enumerated()), id: \.offset) { Text("•  \($1)").lineLimit(1).foregroundStyle(tones.muted) }
                    if pasted.count > 4 { Footnote("and \(pasted.count - 4) more") }
                    Button("Make it one task") { (text, pasted) = (pasted.joined(separator: " "), []) }.type(.subheadline).padding(.top, 4)
                }
            } else { TextField(new.parentId == nil ? "Call mom tomorrow 17:00" : "New subtask", text: $text, axis: .vertical)
                .type(.title3).lineLimit(1...4).focused($typing).submitLabel(.done).accessibilityIdentifier("new-task")
                .onChange(of: text) { before, after in
                    ignored = moveIgnored(ignored, before: before, after: after)
                    let lines = after.count > before.count + 1 ? linesIn(after) : []
                    if !lines.isEmpty { return (text, pasted) = ("", lines) }
                    // Return adds it, also in a field of several lines.
                    if after.contains("\n") {
                        text = after.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespaces)
                        save()
                    }
                }
            SuggestionChips(text: $text, projectId: parsed.projectId ?? place, isSubtask: new.parentId != nil)
            }
            TextField("Description", text: $about, axis: .vertical).lineLimit(1...5).foregroundStyle(.secondary).continuesLists($about)
            if !parsed.matches.isEmpty { MatchChips(matches: parsed.matches) { ignored.append($0.span) } }
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    Button { picking = true } label: { Label(describe(parsed), systemImage: "calendar") }
                    if new.parentId == nil {
                        PlacePill(projectId: parsed.projectId ?? place ?? state.data.inbox?.id, sectionId: section(parsed)) { chosen = ($0, $1) }
                    }
                    PriorityMenu(value: parsed.priority ?? priority ?? 4, showsValue: true) { priority = $0 }
                    // These end up in the text, where they can be taken out again.
                    if pasted.isEmpty {
                        let labels = state.labels.filter { !parsed.labels.contains($0) }, people = state.members(of: parsed.projectId ?? place ?? state.data.inbox?.id ?? "")
                        if !labels.isEmpty { Menu("Label", systemImage: "tag") { ForEach(labels, id: \.self) { label in Button("@\(label)") { write("@\(label)") } } } }
                        if people.count > 1 { Menu(people.first { $0.id == parsed.assigneeId }?.name ?? "Assign", systemImage: "person") { ForEach(people) { person in Button(person.name) { write("+\(person.name)") } } } }
                    }
                }
                .buttonStyle(.bordered).controlSize(.small)
            }
            .scrollIndicators(.hidden)
            HStack(spacing: 14) {
                Button(added > 0 && draft.isEmpty ? "Done" : "Cancel", action: cancel).accessibilityIdentifier("cancel-task")
                if added > 0 { Label(added == 1 ? "Added" : "\(added) added", systemImage: "checkmark").type(.footnote).foregroundStyle(.secondary) }
                Spacer()
                Button(pasted.isEmpty ? "Add" : "Add \(pasted.count) tasks", action: save).buttonStyle(.borderedProminent).foregroundStyle(isReady(parsed) ? tones.onAccent : tones.muted).disabled(!isReady(parsed)).accessibilityIdentifier("save-task")
            }
        }
        // Less below it, as the system leaves room there too.
        .padding([.horizontal, .top], 20).padding(.bottom, 6).fixedSize(horizontal: false, vertical: true)
        .onGeometryChange(for: CGFloat.self) { $0.size.height.rounded(.up) } action: { height = $0 }
        .surface(tones)
        .frame(maxHeight: .infinity, alignment: .top).background(tones.background)
        // Only one, as the system picks the highest when there's a keyboard.
        .presentationDetents([.height(height)]).presentationDragIndicator(.visible)
        .onAppear {
            let lines = linesIn(new.text)
            if !lines.isEmpty { pasted = lines } else if !new.text.isEmpty { text = new.text } else if let data = UserDefaults.standard.data(forKey: draftKey), let draft = try? JSONDecoder().decode(Draft.self, from: data) { (text, about, pasted) = (draft.text, draft.about, draft.pasted) }
            typing = true
        }
        .onDisappear(perform: keep).onChange(of: phase) { if phase != .active { keep() } }
        .sheet(isPresented: $picking) { DateSheet(schedule: current(parsed)) { schedule = $0 } }
        .sensoryFeedback(.success, trigger: added)
    }

    /** What is typed counts for more than what was chosen. */
    private func current(_ parsed: Parsed) -> Schedule {
        if parsed.dueDate != nil { return Schedule(dueDate: parsed.dueDate, dueTime: parsed.dueTime, recurrence: parsed.recurrence) }
        return schedule ?? Schedule(dueDate: new.dueDate)
    }

    private func describe(_ parsed: Parsed) -> String {
        let schedule = current(parsed)
        return schedule.dueDate == nil ? "No date" : state.describe(schedule)
    }

    private func isReady(_ parsed: Parsed) -> Bool { !pasted.isEmpty || !parsed.content.isEmpty }
    private func write(_ word: String) { text = "\(text.trimmed) \(word) ".trimmingCharacters(in: .newlines) }

    private var draftKey: String { "draft \(space.account.key) \(new.parentId ?? "")" }
    private var draft: Draft { Draft(text: text, about: about, pasted: pasted) }
    private func keep() { keep(draft) }
    private func keep(_ draft: Draft) { UserDefaults.standard.set(draft.isEmpty ? nil : try? JSONEncoder().encode(draft), forKey: draftKey) }

    /** Unlike swiping it away, this doesn't keep what was typed. */
    private func cancel() {
        let draft = draft
        if !draft.isEmpty {
            var again = new
            again.text = ""
            space.tell("Task not added") {
                keep(draft)
                add(again)
            }
        }
        (text, about, pasted) = ("", "", [])
        dismiss()
    }

    private func save() {
        var parsed = parsed
        guard isReady(parsed) else { return }
        var ids: [String] = []
        if pasted.isEmpty { ids = [space.addTask(input(parsed))] } else {
            ids = space.addTasks(pasted.map { line in
                parsed = parse(line, state.context(projectId: place, subtask: new.parentId != nil))
                if parsed.content.isEmpty { parsed = parse("", state.context(projectId: place)) }
                return input(parsed) + (parsed.content.isEmpty ? ["content": .string(line)] : [:])
            })
        }
        if let before = new.before { space.placeBefore(ids, before) }
        // Ready for the next one.
        added += ids.count
        (text, about, ignored, pasted) = ("", "", [], [])
        typing = true
    }

    /** What is typed counts for more here too. The section this was opened from only fits its own project. */
    private func section(_ parsed: Parsed) -> String? {
        if parsed.projectId != nil || parsed.sectionId != nil { return parsed.sectionId }
        return chosen.map(\.sectionId) ?? new.sectionId
    }

    private func input(_ parsed: Parsed) -> Fields {
        var input = current(parsed).fields + parsed.fields
        if let parent = new.parentId { input["parent_id"] = .string(parent) }
        if input["project_id"] == nil, let place {
            input["project_id"] = .string(place)
            if input["section_id"] == nil { input["section_id"] = JSON(section(parsed)) }
        }
        if input["priority"] == nil, let priority { input["priority"] = JSON(priority) }
        if let label = new.label, !parsed.labels.contains(label) { input["labels"] = JSON(parsed.labels + [label]) }
        if !about.isEmpty { input["description"] = .string(about) }
        return input
    }
}

private func + (a: Fields, b: Fields) -> Fields { a.merging(b) { $1 } }

/** Names of projects, labels, people and sections, for the word that is being typed. */
struct SuggestionChips: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Binding var text: String
    let projectId: String?
    let isSubtask: Bool

    var body: some View {
        let (word, names) = space.state.suggestions(for: text, projectId: projectId, subtask: isSubtask)
        if !names.isEmpty {
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach(names, id: \.self) { name in
                        Button("\(word.prefix(1))\(name)") { text = "\(text.dropLast(word.count))\(word.prefix(1))\(name) " }
                            .type(.footnote).padding(.horizontal, 11).padding(.vertical, 7).background(tones.hover, in: .capsule).buttonStyle(.plain)
                    }
                }
            }
            .scrollIndicators(.hidden)
        }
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
                            Image(systemName: icon(match.kind))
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
        case .wait: "hourglass"
        case .repeat: "repeat"
        case .date: "calendar"
        case .time: "clock"
        case .priority: "flag"
        case .project: "list.bullet"
        case .section: "rectangle.split.1x2"
        case .label: "tag"
        case .person: "person"
        }
    }
}

struct PlacePill: View {
    @Environment(Space.self) private var space
    let projectId: String?
    let sectionId: String?
    let pick: (String, String?) -> Void

    var body: some View {
        let project = space.state.project(projectId)
        Menu { PlaceMenu(projectId: projectId, sectionId: sectionId, pick: pick) } label: {
            Label([project?.name ?? "Project", space.state.section(sectionId)?.name].compactMap { $0 }.joined(separator: " / "), systemImage: project?.isInbox == false ? "list.bullet" : "tray")
        }
        .accessibilityIdentifier("place")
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

    init(schedule: Schedule, done: @escaping (Schedule) -> Void) {
        _schedule = State(initialValue: schedule)
        self.done = done
    }

    var body: some View {
        let today = space.state.today
        NavigationStack {
            PageForm {
                Section {
                    TextField("Every friday 9:00", text: $typed).autocorrectionDisabled().submitLabel(.done).onSubmit { finish(result) }.accessibilityIdentifier("typed-date")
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
                    quick("Today", "star", today)
                    quick("Tomorrow", "sunrise", day(today, plus: 1))
                    quick("Next week", "calendar.badge.clock", parseDate("next week", space.state.context(projectId: nil)).dueDate)
                    Button("No date", systemImage: "calendar.badge.minus", role: .destructive) { finish(Schedule()) }.foregroundStyle(tones.danger)
                }
                Section {
                    DatePicker("Day", selection: Binding(get: { toDate(schedule.dueDate ?? today) }, set: { schedule.dueDate = localDate($0) }), displayedComponents: .date)
                        .datePickerStyle(.graphical).environment(\.calendar, calendar)
                    Toggle("Time", isOn: Binding(get: { schedule.dueTime != nil }, set: { on in
                        schedule.dueTime = on ? "09:00" : nil
                        if on { schedule.dueDate = schedule.dueDate ?? today }
                    }))
                    if let time = schedule.dueTime {
                        DatePicker("At", selection: Binding(get: { toDate(today, time) }, set: { schedule.dueTime = localTime($0) }), displayedComponents: .hourAndMinute)
                    }
                    Picker("Repeat", selection: Binding(get: { schedule.recurrence }, set: { rule in
                        schedule.recurrence = rule
                        if rule != nil { schedule.dueDate = schedule.dueDate ?? today }
                    })) {
                        Text("Never").tag(String?.none)
                        ForEach(rules, id: \.self) { Text(describeRule($0).capitalizedFirst).tag(Optional($0)) }
                    }
                }
            }
            .navigationTitle("Date").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Done") { finish(typed.isEmpty ? schedule : result) } }
            }
        }
        .presentationDetents([.large])
    }

    private var result: Schedule { reschedule(schedule, parseDate(typed, space.state.context(projectId: nil)), today: space.state.today) }

    /** What is usual for the day, and what it has now. */
    private var rules: [String] {
        let number = Int((schedule.dueDate ?? space.state.today).suffix(2)) ?? 1
        let usual = ["FREQ=DAILY", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", "FREQ=WEEKLY", "FREQ=WEEKLY;INTERVAL=2", "FREQ=MONTHLY;BYMONTHDAY=\(number)", "FREQ=YEARLY"]
        return usual + [schedule.recurrence].compactMap { $0 }.filter { !usual.contains($0) }
    }

    private var calendar: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        // Where Sunday is the first.
        calendar.firstWeekday = (space.state.settings.weekStart + 1) % 7 + 1
        return calendar
    }

    @ViewBuilder private func quick(_ title: String, _ icon: String, _ date: String?) -> some View {
        if let date {
            Button { finish(Schedule(dueDate: date, dueTime: schedule.dueTime, recurrence: schedule.recurrence)) } label: {
                HStack {
                    Label(title, systemImage: icon)
                    Spacer()
                    Text(toDate(date).formatted(.dateTime.weekday(.abbreviated).day())).foregroundStyle(.secondary)
                }
            }
        }
    }

    private func finish(_ schedule: Schedule) {
        done(schedule)
        dismiss()
    }
}

extension String {
    var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}
