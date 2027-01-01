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
}

struct QuickAddSheet: View {
    @Environment(\.tones) private var tones
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let new: NewTask
    @State private var text = ""
    @State private var about = ""
    /** Words that someone said mean nothing. */
    @State private var ignored: [Span] = []
    /** Chosen instead of typed. */
    @State private var project: String?
    @State private var schedule: Schedule?
    @State private var priority: Int?
    @State private var picking = false
    @State private var added = 0
    @FocusState private var typing: Bool

    private var state: Overview { space.state }
    private var place: String? { project ?? new.projectId }
    private var parsed: Parsed { parse(text, state.context(projectId: place, subtask: new.parentId != nil, ignored: ignored)) }

    var body: some View {
        let parsed = parsed
        VStack(alignment: .leading, spacing: 12) {
            TextField(new.parentId == nil ? "Call mom tomorrow 17:00" : "New subtask", text: $text, axis: .vertical)
                .type(.title3).lineLimit(1...4).focused($typing).submitLabel(.done).accessibilityIdentifier("new-task")
                .onChange(of: text) { before, after in
                    ignored = moveIgnored(ignored, before: before, after: after)
                    // Return adds it, also in a field of several lines.
                    if after.contains("\n") {
                        text = after.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespaces)
                        save()
                    }
                }
            TextField("Description", text: $about, axis: .vertical).lineLimit(1...5).foregroundStyle(.secondary)
            if !parsed.matches.isEmpty { MatchChips(matches: parsed.matches) { ignored.append($0.span) } }
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    Button { picking = true } label: { Label(describe(parsed), systemImage: "calendar") }
                    if new.parentId == nil {
                        ProjectMenu(projectId: parsed.projectId ?? place ?? state.data.projects.first(where: \.isInbox)?.id) { project = $0 }
                    }
                    PriorityMenu(value: parsed.priority ?? priority ?? 4) { priority = $0 }
                }
                .buttonStyle(.bordered).controlSize(.small)
            }
            .scrollIndicators(.hidden)
            HStack {
                if added > 0 { Label(added == 1 ? "Added" : "\(added) added", systemImage: "checkmark").type(.footnote).foregroundStyle(.secondary) }
                Spacer()
                Button("Add", action: save).buttonStyle(.borderedProminent).foregroundStyle(parsed.content.isEmpty ? tones.muted : tones.onAccent).disabled(parsed.content.isEmpty).accessibilityIdentifier("save-task")
            }
        }
        .padding(20).surface(tones)
        .frame(maxHeight: .infinity, alignment: .top).background(tones.background)
        .presentationDetents([.height(parsed.matches.isEmpty ? 230 : 270), .medium]).presentationDragIndicator(.visible)
        .onAppear { typing = true }
        .interactiveDismissDisabled(!text.isEmpty && !about.isEmpty)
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

    private func save() {
        let parsed = parsed
        guard !parsed.content.isEmpty else { return }
        var input = current(parsed).fields + parsed.fields
        if let parent = new.parentId { input["parent_id"] = .string(parent) }
        if input["project_id"] == nil, let place {
            input["project_id"] = .string(place)
            // Only when it stays in the project that this was opened from.
            if input["section_id"] == nil, place == new.projectId { input["section_id"] = JSON(new.sectionId) }
        }
        if input["priority"] == nil, let priority { input["priority"] = JSON(priority) }
        if let label = new.label, !parsed.labels.contains(label) { input["labels"] = JSON(parsed.labels + [label]) }
        if !about.isEmpty { input["description"] = .string(about) }
        space.addTask(input)
        // Ready for the next one.
        added += 1
        (text, about, ignored) = ("", "", [])
        typing = true
    }
}

private func + (a: Fields, b: Fields) -> Fields { a.merging(b) { $1 } }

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

struct ProjectMenu: View {
    @Environment(Space.self) private var space
    let projectId: String?
    let pick: (String) -> Void

    var body: some View {
        Menu {
            ForEach(space.state.activeProjects) { project in Button(project.name, systemImage: project.id == projectId ? "checkmark" : project.isInbox ? "tray" : "list.bullet") { pick(project.id) } }
        } label: { Label(space.state.project(projectId)?.name ?? "Project", systemImage: space.state.project(projectId)?.isInbox == false ? "list.bullet" : "tray") }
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
