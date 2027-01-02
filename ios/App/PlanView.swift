// Going through the tasks to decide what to do today.

import SwiftUI
import WobboCore

struct PlanView: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.add) private var add
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var stats: Stats?
    @State private var backwards = false
    @State private var steps = 0
    @State private var picking: ToPlan?
    /** The sky is out of sight, so the clock is on top of the page. */
    @State private var isPast = false

    private var planning: Planning { space.planning }

    var body: some View {
        let state = space.state, progress = planning.progress
        Group {
            if let current = progress.current {
                GeometryReader { page in ScrollView {
                    sky(isDone: false, above: page.safeAreaInsets.top)
                        .onGeometryChange(for: Bool.self) { $0.frame(in: .named("plan")).maxY < 40 } action: { isPast = $0 }
                    VStack(spacing: 14) {
                        PlanCard(item: current, count: "\(progress.number) of \(progress.total)") { if planning.progress.current?.task.id == current.task.id { act { planning.complete(current) } } }
                            .modifier(Swiped { isRight in
                                steps += 1
                                backwards = false
                                withAnimation(.snappy) { planning.choose(current, ["due_date": .string(isRight ? state.today : day(state.today, plus: 1))]) }
                            })
                            .id(current.task.id)
                            .transition(.asymmetric(insertion: still ? .opacity : .move(edge: backwards ? .leading : .trailing).combined(with: .opacity), removal: .opacity))
                        choices(current)
                        HStack {
                            Button("Back", systemImage: "chevron.left") { act(back: true) { planning.goBack() } }.disabled(!progress.canGoBack)
                            Spacer()
                            Button("Already done", systemImage: "checkmark") { act { planning.complete(current) } }
                            Spacer()
                            Button("That’s enough") { act { planning.finish() } }
                        }
                        .buttonStyle(.borderless).type(.subheadline)
                        fullness
                    }
                    // The card lies over the hills.
                    .padding(.horizontal, 20).padding(.top, -46).padding(.bottom, 20).frame(maxWidth: 680)
                }
                .scrollBounceBehavior(.basedOnSize)
                .coordinateSpace(.named("plan")) }
            } else {
                VStack(spacing: 0) {
                    sky(isDone: true, above: nil)
                    PageList {
                        dayList(progress)
                        fullness.listRowSeparator(.hidden)
                    }
                    .contentMargins(.top, 16, for: .scrollContent)
                }
                .onAppear { isPast = false }
            }
        }
        .background(tones.background.ignoresSafeArea())
        .navigationBarTitleDisplayMode(.inline).toolbarBackground(.hidden, for: .navigationBar)
        // The clock and such are on top of the sky.
        .toolbarColorScheme(isPast ? nil : isSkyDark ? .dark : .light, for: .navigationBar)
        .sensoryFeedback(.selection, trigger: steps)
        .sheet(item: $picking) { item in
            DateSheet(schedule: item.task.schedule) { new in
                act { planning.choose(item, ["due_date": JSON(new.dueDate), "due_time": JSON(new.dueTime), "recurrence": JSON(new.recurrence)]) }
            }
        }
        .loads("/stats?days=70", into: $stats)
        // Whoever doesn't see it would choose for a task they never heard of.
        .onChange(of: progress.current?.task.id) { if let next = planning.progress.current { AccessibilityNotification.Announcement("\(planning.progress.number) of \(planning.progress.total): \(next.task.name)").post() } }
        // Also when the next day starts while this is open.
        .onChange(of: state.today, initial: true) { planning.open() }
        .onChange(of: [progress.current?.task.id, "\(progress.number) \(space.connection.loaded) \(space.connection.online)"], initial: true) { planning.finishWhenDone() }
    }

    private var isSkyDark: Bool { isDark(Light.at(hour(.now)).look.ink) == false }
    private func hour(_ time: Date) -> Double {
        let clock = localTime(time).split(separator: ":").compactMap { Double($0) }
        return clock[0] + clock[1] / 60
    }

    private func act(back: Bool = false, _ run: () -> Void) {
        backwards = back
        steps += 1
        withAnimation(.snappy, run)
    }

    /** With how much is above it, if it scrolls along. */
    private func sky(isDone: Bool, above: CGFloat?) -> some View {
        TimelineView(.everyMinute) { time in header(time.date, isDone: isDone, above: above) }
    }

    private func header(_ time: Date, isDone: Bool, above: CGFloat?) -> some View {
        let hour = hour(time)
        let greeting = hour < 5 ? "Still up" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening"
        let name = space.state.user?.name.split(separator: " ").first.map(String.init) ?? ""
        return VStack(alignment: .leading, spacing: 2) {
            Text(isDone ? "Your day" : "\(greeting), \(name)").type(.title, .bold)
            Text(formatLongDate(space.state.today)).type(.body)
        }
        .foregroundStyle(Color(hex: Light.at(hour).look.ink))
        .padding(.horizontal, 20).padding(.top, 4).padding(.bottom, 112).frame(maxWidth: .infinity, alignment: .leading)
        .background {
            let land = LivelyLandscape(hour: hour, day: space.state.today)
            if let above { land.padding(.top, -above) } else { land.ignoresSafeArea(edges: .top) }
        }
    }

    private func choices(_ item: ToPlan) -> some View {
        let today = space.state.today, tomorrow = day(today, plus: 1), next = planning.skips(item.task)
        return LazyVGrid(columns: [GridItem(.flexible(), spacing: 9), GridItem(.flexible())], spacing: 9) {
            choice("Today", item.reason.isSuggestion && item.reason != .good ? "Get ahead" : "I’ll do it", "star", main: true) { planning.choose(item, ["due_date": .string(today)]) }
            choice("Tomorrow", String(formatLongDate(tomorrow).split(separator: " ")[0]), "sunrise") { planning.choose(item, ["due_date": .string(tomorrow)]) }
            choice("Later", "Pick a day", "calendar") { picking = item }
            if item.reason.isSuggestion { choice("Not now", "Leave it as it is", "arrow.right") { planning.choose(item) } }
            else if let next { choice("Skip it", "Again \(inText(next, today: today))", "repeat") { planning.letGo(item) } }
            else { choice("Let it go", "Takes off the date", "xmark") { planning.letGo(item) } }
        }
        .padding(.vertical, 6)
    }

    private func choice(_ name: String, _ hint: String, _ icon: String, main: Bool = false, _ run: @escaping () -> Void) -> some View {
        Button { act(run) } label: {
            HStack(spacing: 11) {
                Image(systemName: icon).font(.title3).foregroundStyle(main ? tones.onAccent : tones.accent).frame(width: 26)
                VStack(alignment: .leading, spacing: 1) {
                    Text(name).type(.subheadline, .semibold)
                    Text(hint).type(.caption).opacity(0.85).lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .foregroundStyle(main ? tones.onAccent : tones.text)
            .padding(13).background(main ? tones.fill : tones.hover, in: .rect(cornerRadius: 14)).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder private func dayList(_ progress: Planning.Progress) -> some View {
        let mine = planning.myDay
        if mine.isEmpty { ContentUnavailableView("Nothing planned", systemImage: "sun.max", description: Text("A day off, or room for something new.")).listRowSeparator(.hidden) }
        Section { TaskRows(tasks: mine, canMove: true, onOrder: space.saveOrder) }.listSectionSeparator(.hidden, edges: .top)
        Group {
            Button("Add task", systemImage: "plus") { add(NewTask(dueDate: space.state.today)) }.foregroundStyle(.tint)
            if mine.count > 1 { Footnote("Hold a task to drag it into the order you want to do them. Those with a time follow the clock.") }
            HStack {
                if progress.canGoBack { Button("Back", systemImage: "chevron.left") { act(back: true) { planning.goBack() } } }
                else if !space.state.toPlan.isEmpty { Button("Go through it again", systemImage: "repeat") { act { planning.again() } } }
                Spacer()
                Button("Start my day") {
                    planning.finish()
                    dismiss()
                }
                .buttonStyle(.borderedProminent).tint(tones.fill).foregroundStyle(tones.onAccent)
            }
            .buttonStyle(.borderless)
        }
        .listRowSeparator(.hidden)
    }

    @ViewBuilder private var fullness: some View {
        let today = space.state.today, completed = (stats?.recent ?? []).map { localDate(ms: $0.at) }
        let planned = planning.chosen, done = completed.count { $0 == today }, pace = usualPace(completed, today: today)
        let words = describeDay(planned: planned, done: done, pace: pace), dots = min(24, max(planned + done, pace?.count ?? 0))
        if dots > 0 {
            VStack(spacing: 8) {
                HStack(spacing: 4) {
                    ForEach(0..<dots, id: \.self) { i in
                        Circle().fill(i < done ? tones.fill.opacity(0.4) : i >= done + planned ? tones.line : pace.map { i >= $0.count } == true ? tones.soon : tones.fill).frame(width: 9, height: 9)
                    }
                }
                .accessibilityHidden(true)
                Text(words.text).type(.footnote).foregroundStyle(words.over ? tones.soon : tones.muted).multilineTextAlignment(.center)
            }
            .frame(maxWidth: .infinity).padding(.vertical, 8)
        }
    }
}

/** To the right is for today, and to the left for tomorrow. */
private struct Swiped: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.tones) private var tones
    let done: (_ isRight: Bool) -> Void
    @State private var shift: CGFloat = 0
    /** Goes back by itself, also when the system takes over, such as for a screenshot. Then `onEnded` isn't called. */
    @GestureState private var isHeld = false
    @State private var width: CGFloat = 1
    /** On its way off the screen. */
    @State private var thrown = false
    private let reach: CGFloat = 84

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .topLeading) { mark("Today", 1) }.overlay(alignment: .topTrailing) { mark("Tomorrow", -1) }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = max(1, $0) }
            .rotationEffect(.degrees(still ? 0 : shift / width * 9)).offset(x: shift).opacity(min(1, max(0, 1.5 - abs(shift) / width)))
            .sensoryFeedback(.impact, trigger: abs(shift) > reach) { !$0 && $1 }
            .highPriorityGesture(
                DragGesture(minimumDistance: 18)
                    .updating($isHeld) { _, held, _ in held = true }
                    .onChanged { drag in if !thrown, shift != 0 || abs(drag.translation.width) > abs(drag.translation.height) { shift = drag.translation.width } }
                    .onEnded { _ in
                        guard !thrown else { return }
                        if abs(shift) > reach { throwOff(shift > 0) } else { putBack() }
                    }
            )
            .onChange(of: isHeld) { if !isHeld { DispatchQueue.main.async { if !thrown { putBack() } } } }
    }

    private func putBack() { if shift != 0 { withAnimation(.snappy) { shift = 0 } } }

    /** Doesn't wait for the animation itself, as that may never tell that it ended. */
    private func throwOff(_ isRight: Bool) {
        thrown = true
        withAnimation(.easeIn(duration: 0.18)) { shift = (isRight ? 1.5 : -1.5) * width }
        Job {
            try? await Job.sleep(for: .milliseconds(180))
            done(isRight)
            // There is another card by now. If not, this one has to come back.
            try? await Job.sleep(for: .milliseconds(600))
            thrown = false
            putBack()
        }
    }

    /** The buttons below say this already. */
    private func mark(_ text: String, _ direction: CGFloat) -> some View {
        let isArmed = shift * direction > reach
        return Text(text).type(.subheadline, .semibold).foregroundStyle(isArmed ? tones.onAccent : tones.text).padding(.horizontal, 14).padding(.vertical, 5)
            .background(isArmed ? tones.fill : tones.hover, in: .capsule).padding(.horizontal, 14).offset(y: -9).opacity(min(1, max(0, shift * direction / reach))).accessibilityHidden(true)
    }
}

extension ToPlan: @retroactive Identifiable { public var id: String { task.id } }

private struct PlanCard: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.open) private var open
    let item: ToPlan
    let count: String
    let complete: () -> Void
    /** Shown as done for a moment, before the next one comes. */
    @State private var checked = false

    private func check() {
        guard !checked else { return }
        checked = true
        Job {
            try? await Job.sleep(for: .milliseconds(260))
            complete()
            // If there is no other card by now.
            try? await Job.sleep(for: .milliseconds(600))
            checked = false
        }
    }

    var body: some View {
        let state = space.state, task = item.task, project = state.project(task.projectId)
        VStack(alignment: .leading, spacing: 9) {
                HStack {
                    Text(why).type(.footnote, .semibold).foregroundStyle(item.reason == .overdue ? tones.overdue : tones.accent)
                    Spacer()
                    Text(count).type(.footnote).foregroundStyle(.secondary)
                }
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    // Takes as little room as the circle does. What can be tapped is larger.
                    CheckButton(style: .title2, task: task, done: checked, toggle: check).imageScale(.small).padding(.leading, -6).padding(.trailing, -4).padding(.vertical, -6)
                    Button { open(.task(task.id)) } label: { Text(task.name).type(.title2, .semibold).strikethrough(checked).foregroundStyle(checked ? tones.muted : tones.text).lineLimit(6).multilineTextAlignment(.leading) }
                        .buttonStyle(.plain).accessibilityHint("Opens the task")
                }
                let about = summaryOf(task.description)
                if !about.isEmpty { Text(about).foregroundStyle(.secondary).lineLimit(3) }
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 6) { ProjectMark(project: project); Text(project?.name ?? "") }
                    if let parent = state.task(task.parentId) { Label(parent.name, systemImage: "checklist") }
                    if task.priority < 4 { Label { Text(priorityNames[task.priority]) } icon: { Image(systemName: "flag").foregroundStyle(tones.priority(task.priority)) } }
                    if let time = task.dueTime { Label(formatTime(time, hour12: state.hour12), systemImage: "clock") }
                    if let rule = task.recurrence { Label(describeRule(rule), systemImage: "repeat") }
                    let below = state.subtasks(of: task.id).count { !$0.isDone }
                    if below > 0 { Label("\(below) subtask\(below == 1 ? "" : "s") to do", systemImage: "checklist") }
                    if !task.labels.isEmpty { Label(task.labels.joined(separator: ", "), systemImage: "tag") }
                    let others = state.members(of: task.projectId).filter { $0.id != state.me }
                    if let first = others.first { Label("Also for \(others.count == 1 ? first.name : "\(others.count) others")", systemImage: "person.2") }
                }
                .type(.footnote).foregroundStyle(.secondary).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(18)
            .background(tones.raised, in: .rect(cornerRadius: 18)).overlay { RoundedRectangle(cornerRadius: 18).strokeBorder(tones.line, lineWidth: 1) }
            .shadow(color: .black.opacity(0.08), radius: 8, y: 2)
            .contentShape(Rectangle()).onTapGesture { open(.task(task.id)) }
    }

    private var why: String {
        let task = item.task, today = space.state.today
        switch item.reason {
        case .overdue: return "Was due \(inText(task.dueDate!, today: today))"
        case .today: return "Due today"
        case .good: return describeRipeness(task, today: today)
        default: return task.dueDate.map { "Coming up \(inText($0, today: today))" } ?? "Important, without a date"
        }
    }
}
