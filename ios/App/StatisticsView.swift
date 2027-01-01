// How much gets done.

import Charts
import SwiftUI
import WobboCore

/** Something from the server that isn't part of the state. Loads again when anything changes. */
private struct Loads<T: Decodable & Sendable>: ViewModifier {
    @Environment(Space.self) private var space
    let path: String
    @Binding var value: T?
    @Binding var missing: Bool

    func body(content: Content) -> some View {
        let connection = space.connection
        content.task(id: "\(path) \(connection.loads) \(connection.online) \(connection.waiting)") {
            if value == nil { value = space.remembered(path) }
            // Not for every step of something that changes a lot.
            try? await Job.sleep(for: .milliseconds(200))
            if Job.isCancelled { return }
            let result: T? = await space.load(path)
            if Job.isCancelled { return }
            if let result { value = result }
            missing = value == nil
        }
    }
}
extension View {
    func loads<T: Decodable & Sendable>(_ path: String, into value: Binding<T?>, missing: Binding<Bool> = .constant(false)) -> some View { modifier(Loads(path: path, value: value, missing: missing)) }
}

struct StatisticsView: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @AppStorage("statistics") private var period = Period.day
    @State private var stats: Stats?
    @State private var missing = false
    @State private var column: String?

    var body: some View {
        ScrollView {
            if let stats { all(stats).padding(.horizontal, 16).padding(.bottom, 30) }
            else if missing { ContentUnavailableView("Not available offline yet", systemImage: "chart.bar", description: Text("Statistics show up here after opening this page once with a connection.")).padding(.top, 60) }
            else { ProgressView().padding(.top, 80) }
        }
        .surface(tones).navigationTitle("Statistics").loads("/stats", into: $stats, missing: $missing)
    }

    @ViewBuilder private func all(_ stats: Stats) -> some View {
        let state = space.state, today = state.today, goal = state.settings.goal, weekStart = state.settings.weekStart
        let completed = stats.recent.map { (day: localDate(ms: $0.at), project: state.project($0.projectId)?.id) }
        let byDay = completed.reduce(into: [String: Int]()) { $0[$1.day, default: 0] += 1 }
        let done = byDay[today] ?? 0, week = startOfWeek(today, weekStart: weekStart)
        let thisWeek = completed.count { (week...today).contains($0.day) }
        // Up to the same day, so that the comparison is fair.
        let more = thisWeek - completed.count { (day(week, plus: -7)...day(today, plus: -7)).contains($0.day) }
        let days = Set(byDay.keys), inARow = streak(days, today: today), longest = longestStreak(days), overdue = state.open.count { isOverdue($0, today: today) }
        VStack(alignment: .leading, spacing: 10) {
            Grid(horizontalSpacing: 10, verticalSpacing: 10) {
                GridRow {
                    Tile(icon: "target", title: "Completed today", value: done, unit: goal > 0 ? "of \(goal)" : "", note: goal == 0 ? "" : done >= goal ? "Goal reached" : "\(goal - done) to go", part: goal > 0 ? min(1, Double(done) / Double(goal)) : nil)
                    Tile(icon: "calendar", title: "This week", value: thisWeek, note: more == 0 ? "Same as last week by now" : "\(abs(more)) \(more > 0 ? "more" : "fewer") than last week by now")
                }
                GridRow {
                    Tile(icon: "flame", title: "Streak", value: inARow, unit: inARow == 1 ? "day" : "days", note: inARow > 0 && done == 0 ? "Complete a task to keep it going" : longest > inARow ? "Longest was \(longest) day\(longest == 1 ? "" : "s")" : inARow > 1 ? "Your longest so far" : "Days in a row with a completed task")
                    Tile(icon: "trophy", title: "All time", value: stats.total, note: "\(state.open.count) open\(overdue > 0 ? ", \(overdue) overdue" : "")")
                }
            }
            if stats.total == 0 { ContentUnavailableView("Nothing to count yet", systemImage: "chart.bar", description: Text("Complete a task and it shows up here.")) } else {
                let starts = periods(today: today, period, weekStart: weekStart), inRange = completed.filter { $0.day >= starts[0] }
                Picker("Period", selection: $period) { ForEach(Period.allCases, id: \.self) { Text($0.title) } }.pickerStyle(.segmented).padding(.top, 8)
                Text("Completed per \(period.rawValue)").type(.headline).padding(.top, 8)
                Text(total(inRange.map(\.day), today)).type(.footnote).foregroundStyle(.secondary)
                chart(starts, inRange.reduce(into: [:]) { $0[startOf($1.day, period, weekStart: weekStart), default: 0] += 1 }, goal: period == .day && goal > 0 ? goal : nil)
                Text("Past year").type(.headline).padding(.top, 12)
                if let busiest = busiestWeekday(byDay) { Text("Most gets done on \(busiest)s").type(.footnote).foregroundStyle(.secondary) }
                Heatmap(counts: byDay, today: today, weekStart: weekStart)
                projects(inRange.map(\.project))
            }
        }
    }

    private func total(_ days: [String], _ today: String) -> String {
        guard let first = days.min() else { return "0 in total" }
        let active = toDate(first).distance(to: toDate(today)) / 86400 + 1
        return "\(days.count) in total" + (active > 1.5 ? ", \((Double(days.count) / active.rounded()).formatted(.number.precision(.fractionLength(1)))) a day on average" : "")
    }

    private func label(_ start: String) -> String { period == .month ? shortMonth(start) : shortDate(start) }
    private func name(_ start: String) -> String { period == .month ? "\(shortMonth(start)) \(start.prefix(4))" : period == .week ? "Week of \(shortDate(start))" : shortDate(start) }

    @ViewBuilder private func chart(_ starts: [String], _ counts: [String: Int], goal: Int?) -> some View {
        let chosen = column.flatMap { starts.contains($0) ? $0 : nil }
        Text(chosen.map { "\(name($0)): \(counts[$0] ?? 0)" } ?? (goal.map { "The dashed line is your goal of \($0)" } ?? "Tap a column to see its value")).type(.footnote).foregroundStyle(.secondary)
        Chart {
            ForEach(starts, id: \.self) { start in
                BarMark(x: .value("Start", start), y: .value("Completed", counts[start] ?? 0), width: .ratio(0.72)).cornerRadius(3)
                    .foregroundStyle(tones.accent.opacity(chosen == nil || chosen == start ? 1 : 0.45)).accessibilityLabel(name(start)).accessibilityValue("\(counts[start] ?? 0)")
            }
            if let goal { RuleMark(y: .value("Goal", goal)).foregroundStyle(tones.soon).lineStyle(StrokeStyle(lineWidth: 1.5, dash: [5, 4])) }
        }
        .chartXScale(domain: starts).chartXSelection(value: $column)
        .chartXAxis(.hidden)
        .chartYAxis {
            AxisMarks(position: .leading, values: .automatic(desiredCount: 4)) { mark in
                if let count = mark.as(Double.self), count == count.rounded() {
                    AxisGridLine().foregroundStyle(tones.line)
                    AxisValueLabel { Text("\(Int(count))").foregroundStyle(tones.muted) }
                }
            }
        }
        .frame(height: 180)
        HStack {
            Text(label(starts[0]))
            Spacer()
            Text(label(starts[starts.count / 2]))
            Spacer()
            Text(label(starts.last!))
        }
        .type(.caption).foregroundStyle(.secondary).padding(.leading, 20).accessibilityHidden(true)
    }

    @ViewBuilder private func projects(_ all: [String?]) -> some View {
        let counts = all.reduce(into: [String?: Int]()) { $0[$1, default: 0] += 1 }.sorted { ($0.value, $1.key ?? "") > ($1.value, $0.key ?? "") }
        if !counts.isEmpty { Text("By project").type(.headline).padding(.top, 12) }
        let shown = counts.count > 9 ? Array(counts.prefix(8)) : counts, most = counts.first?.value ?? 1
        ForEach(shown, id: \.key) { id, count in
            let project = space.state.project(id)
            bar(project?.name ?? "Deleted or left", project, count, most)
        }
        if counts.count > 9 { bar("\(counts.count - 8) other projects", nil, counts.dropFirst(8).reduce(0) { $0 + $1.value }, most) }
    }

    private func bar(_ name: String, _ project: Project?, _ count: Int, _ most: Int) -> some View {
        VStack(spacing: 4) {
            HStack(spacing: 8) {
                ProjectMark(project: project)
                Text(name).lineLimit(1)
                Spacer()
                Text("\(count)").foregroundStyle(.secondary)
            }
            .type(.subheadline)
            Meter(part: min(1, Double(count) / Double(most)), height: 8, track: .clear)
        }
        .accessibilityElement(children: .ignore).accessibilityLabel("\(name): \(count)")
    }
}

private struct Meter: View {
    @Environment(\.tones) private var tones
    let part: Double
    let height: CGFloat
    let track: Color
    var body: some View {
        GeometryReader { area in Capsule().fill(tones.accent).frame(width: part == 0 ? 0 : max(height, area.size.width * part)) }.frame(height: height).background(track, in: .capsule)
    }
}

private struct Tile: View {
    @Environment(\.tones) private var tones
    @Environment(\.theme) private var theme
    let icon: String
    let title: String
    let value: Int
    var unit = ""
    let note: String
    var part: Double?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Label { Text(title).foregroundStyle(tones.muted) } icon: { Image(systemName: icon).foregroundStyle(tones.accent) }.type(.footnote).lineLimit(1).minimumScaleFactor(0.8)
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Text(value.formatted()).type(.title, .semibold)
                Text(unit).type(.footnote).foregroundStyle(.secondary)
            }
            if let part { Meter(part: part, height: 5, track: tones.line) }
            Text(note).type(.footnote).foregroundStyle(.secondary)
        }
        .padding(14).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).background(tones.hover, in: .rect(cornerRadius: 14 * theme.round))
        .accessibilityElement(children: .combine)
    }
}

/** A year of days, darker when more happened. */
private struct Heatmap: View {
    @Environment(\.tones) private var tones
    let counts: [String: Int]
    let today: String
    let weekStart: Int
    @State private var chosen: String?
    private let cell: CGFloat = 15

    var body: some View {
        let weeks = weeksUntil(today, weekStart: weekStart), all = weeks.flatMap(\.days).map { counts[$0] ?? 0 }, steps = thresholds(all)
        ScrollView(.horizontal) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 0) { ForEach(weeks, id: \.days[0]) { Text($0.month).type(.caption).foregroundStyle(.secondary).fixedSize().frame(width: cell, alignment: .leading) } }
                Canvas { context, _ in
                    for (x, week) in weeks.enumerated() {
                        for (y, day) in week.days.enumerated() {
                            let level = levelOf(counts[day] ?? 0, steps), box = Path(roundedRect: CGRect(x: CGFloat(x) * cell, y: CGFloat(y) * cell, width: cell - 2, height: cell - 2), cornerRadius: 3)
                            context.fill(box, with: .color(level == 0 ? tones.hover : tones.accent.opacity(0.25 * Double(level))))
                            if day == chosen { context.stroke(box, with: .color(tones.text), lineWidth: 1.5) }
                        }
                    }
                }
                .frame(width: cell * CGFloat(weeks.count), height: cell * 7).contentShape(Rectangle())
                .onTapGesture { at in
                    let x = Int(at.x / cell), y = Int(at.y / cell)
                    if weeks.indices.contains(x), weeks[x].days.indices.contains(y) { chosen = weeks[x].days[y] }
                }
            }
        }
        // What happened lately matters most.
        .defaultScrollAnchor(.trailing).scrollIndicators(.hidden)
        .accessibilityElement(children: .ignore).accessibilityLabel("\(all.reduce(0, +)) completed in the past year")
        Text(chosen.map { "\(shortDate($0)) \($0.prefix(4)): \(counts[$0] ?? 0) completed" } ?? "Tap a day to see how much was completed").type(.footnote).foregroundStyle(.secondary)
    }
}

struct FeatureSettings: View {
    @Environment(Space.self) private var space

    var body: some View {
        let settings = space.state.settings
        PageForm {
            Section {
                ForEach(Feature.allCases, id: \.self) { feature in
                    Toggle(isOn: Binding(get: { settings.uses(feature) }, set: { space.updateSettings(["feature_\(feature.rawValue)": .bool($0)]) })) {
                        Text(feature.title)
                        Footnote(feature.about)
                    }
                }
            } footer: { Footnote("Turn off what you don’t use. What you have is kept.") }
            if settings.uses(.plan) { Toggle("Suggest to plan my day", isOn: Binding(get: { settings.planHint }, set: { space.updateSettings(["plan_hint": .bool($0)]) })) }
            if settings.uses(.statistics) {
                Stepper(value: Binding(get: { settings.goal }, set: { space.updateSettings(["goal": JSON($0)]) }), in: 0...50) { LabeledContent("Daily goal", value: settings.goal == 0 ? "None" : "\(settings.goal) task\(settings.goal == 1 ? "" : "s")") }
            }
        }
        .navigationTitle("Features").navigationBarTitleDisplayMode(.inline)
    }
}
