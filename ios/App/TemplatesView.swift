import SwiftUI
import WobboCore

/** All templates, to use and manage. */
struct TemplatesView: View {
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @State private var using: TemplateUse?
    @State private var renaming: Template?
    @State private var name = ""
    @State private var removing: Template?

    var body: some View {
        PageForm {
            Section {
                ForEach(space.state.data.templates) { template in
                    TemplateRow(template: template) { using = TemplateUse(template: template) }
                        .contextMenu { actions(template) }
                        .swipeActions { Button("Delete", systemImage: "trash") { removing = template }.tint(.red); Button("Edit", systemImage: "pencil") { open(.project(space.editTemplate(template))) } }
                }
            } footer: { Footnote("Projects and tasks to use again, such as a packing list. Choose “Save as template” in the menu of a project or task to make one. They are just for you.") }
            Section {
                ForEach(exampleTemplates, id: \.name) { template in TemplateRow(template: template) { using = TemplateUse(template: template) } }
            } header: { Text("Examples") } footer: { Footnote("Make a project from one, change it, and save it as a template of your own.") }
        }
        .navigationTitle("Templates").navigationBarTitleDisplayMode(.inline)
        .sheet(item: $using) { UseTemplateSheet(use: $0) }
        .alert("Rename template", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } }), presenting: renaming) { template in
            TextField("Name", text: $name)
            Button("Cancel", role: .cancel) {}
            Button("Save") { if !name.trimmed.isEmpty { space.saveTemplate(name.trimmed, template.data, id: template.id) } }
        }
        .alert("Delete the template “\(removing?.name ?? "")”?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), presenting: removing) { template in
            Button("Delete template", role: .destructive) { space.deleteTemplate(template) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in Text("Projects made from it stay.") }
    }

    @ViewBuilder private func actions(_ template: Template) -> some View {
        Button("Use", systemImage: "plus") { using = TemplateUse(template: template) }
        Button("Edit", systemImage: "pencil") { open(.project(space.editTemplate(template))) }
        Button("Rename", systemImage: "character.cursor.ibeam") { (renaming, name) = (template, template.name) }
        Button("Delete", systemImage: "trash", role: .destructive) { removing = template }
    }
}

private extension Template {
    var key: String { id.isEmpty ? name : id }
}

extension String {
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
}

private struct TemplateRow: View {
    let template: Template
    let use: () -> Void
    var body: some View {
        Button(action: use) {
            HStack(spacing: 14) {
                Circle().fill(Color(rgb: projectColor(template.data.color))).frame(width: 11, height: 11)
                VStack(alignment: .leading, spacing: 2) {
                    Text(template.name)
                    Footnote(describe(template.data))
                }
                Spacer()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/** What to add, and to which project. Without a template it's chosen first. */
struct TemplateUse: Identifiable {
    let id = UUID()
    var template: Template?
    var into: String?
}

struct UseTemplateSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let use: TemplateUse
    @State private var search = ""

    var body: some View {
        NavigationStack {
            if let template = use.template { ApplyTemplate(template: template, into: use.into, finish: { dismiss() }) } else {
                let own = found(space.state.data.templates), examples = found(exampleTemplates)
                PageForm {
                    if space.state.data.templates.isEmpty, search.isEmpty { Footnote("Save a project as a template from its menu, and it shows up here.") }
                    if !own.isEmpty { Section { rows(own) } }
                    if !examples.isEmpty { Section("Examples") { rows(examples) } }
                }
                .overlay { if own.isEmpty, examples.isEmpty { ContentUnavailableView.search(text: search) } }
                .searchable(text: $search, prompt: "Find a template")
                .navigationTitle("Use a template").navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
            }
        }
    }

    private func rows(_ list: [Template]) -> some View {
        ForEach(list, id: \.key) { template in
            NavigationLink { ApplyTemplate(template: template, into: use.into, finish: { dismiss() }) } label: { TemplateRow(template: template) {}.allowsHitTesting(false) }
        }
    }
    /** Also by what is in it. */
    private func found(_ list: [Template]) -> [Template] { search.trimmed.isEmpty ? list : list.filter { each in ([each.name] + each.data.tasks.map { plainOf($0.content) }).contains { $0.localizedStandardContains(search.trimmed) } } }
}

private struct ApplyTemplate: View {
    @Environment(Space.self) private var space
    @Environment(\.open) private var open
    @Environment(\.tones) private var tones
    let template: Template
    let into: String?
    let finish: () -> Void
    /** Empty for a new project. */
    @State private var target = ""
    @State private var name = ""
    @State private var day = ""

    var body: some View {
        let state = space.state, data = template.data, today = state.today, day = day.isEmpty ? firstDay(data, today: today) : day
        let early = data.tasks.count { (dateOf($0, on: day) ?? today) < today }
        PageForm {
            Section {
                Picker("Add to", selection: $target) {
                    Text("A new project").tag("")
                    ForEach(state.activeProjects) { Text($0.name).tag($0.id) }
                }
                if target.isEmpty { TextField("Name", text: $name) }
            }
            if data.hasDates {
                Section {
                    DatePicker("When is it?", selection: Binding(get: { toDate(day) }, set: { self.day = localDate($0) }), displayedComponents: .date)
                } footer: {
                    VStack(alignment: .leading, spacing: 4) {
                        Footnote("The dates below are counted from this day.")
                        if early > 0 { Text("\(early == 1 ? "One task is" : "\(early) tasks are") due before today with this day.").type(.footnote).foregroundStyle(tones.danger) }
                    }
                }
            }
            ForEach(-1..<data.sections.count, id: \.self) { section in
                let tasks = data.tasks.indices.filter { place(data, $0).section == section }
                if section >= 0 || !tasks.isEmpty {
                    Section(section < 0 ? "" : data.sections[section]) {
                        ForEach(tasks, id: \.self) { index in
                            let task = data.tasks[index]
                            HStack(spacing: 10) {
                                Circle().strokeBorder(tones.priority(task.priority), lineWidth: 1.4).frame(width: 13, height: 13)
                                Text(plainOf(task.content)).lineLimit(1)
                                Spacer()
                                if let date = dateOf(task, on: day) { Text([formatDate(date, today: today), task.dueTime.map { formatTime($0, hour12: state.hour12) }].compactMap { $0 }.joined(separator: " ")).foregroundStyle(date < today ? tones.danger : tones.muted) }
                            }
                            .type(.subheadline).padding(.leading, CGFloat(place(data, index).level) * 16)
                        }
                    }
                }
            }
            if !template.id.isEmpty {
                Button("Edit template") {
                    let id = space.editTemplate(template, on: day)
                    finish()
                    open(.project(id))
                }
                .foregroundStyle(.tint)
            }
        }
        .navigationTitle(template.name).navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button(target.isEmpty ? "Create" : "Add") {
                    let id = space.useTemplate(template, on: day, name: target.isEmpty ? name.trimmed : nil, projectId: target.isEmpty ? nil : target)
                    finish()
                    open(.project(id))
                }
                .disabled(target.isEmpty && name.trimmed.isEmpty)
            }
        }
        .onAppear {
            guard name.isEmpty else { return }
            name = template.name
            // A single task goes to a project that is there.
            target = into ?? (data.kind == "project" ? "" : state.activeProjects.first?.id ?? "")
        }
    }

    private func place(_ data: TemplateData, _ index: Int) -> (section: Int, level: Int) {
        var (at, level) = (index, 0)
        while let parent = data.tasks[at].parent, parent < at { (at, level) = (parent, level + 1) }
        return (data.tasks[at].section ?? -1, level)
    }
}

/** Save a project, or a task with its subtasks, as a template. */
struct SaveTemplateSheet: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    let project: Project
    var task: Task?
    @State private var name = ""
    /** The one to replace, or empty. */
    @State private var replaces = ""
    @State private var tasks: [Task] = []
    @State private var include: Bool?
    @State private var day: String?

    private func isOpen(_ each: Task) -> Bool { !each.isDone || each.id == task?.id }

    var body: some View {
        let state = space.state, completed = tasks.count { !isOpen($0) }
        // Such as a packing list where everything was checked off.
        let withCompleted = include ?? (completed > 0 && completed == tasks.count)
        let draft = state.draft(tasks.filter { (withCompleted || isOpen($0)) && (task != nil || !state.isPutAway($0)) }, project: project, task: task, day: day)
        NavigationStack {
            PageForm {
                Section {
                    if !state.data.templates.isEmpty {
                        Picker("Save as", selection: $replaces) {
                            Text("A new template").tag("")
                            ForEach(state.data.templates) { Text("Replace \($0.name)").tag($0.id) }
                        }
                        .onChange(of: replaces) { _, id in if let known = state.data.templates.first(where: { $0.id == id }) { name = known.name } }
                    }
                    TextField("Name", text: $name)
                    if completed > 0 { Toggle(completed == 1 ? "Include a completed task" : "Include \(completed) completed tasks", isOn: Binding(get: { withCompleted }, set: { include = $0 })) }
                } footer: { Footnote("Keeps a copy to use again later. \(describe(draft.data)).") }
                if let from = draft.day {
                    Section {
                        DatePicker("Dates count from", selection: Binding(get: { toDate(from) }, set: { day = localDate($0) }), displayedComponents: .date)
                        ForEach(Array(draft.dated.prefix(6).enumerated()), id: \.offset) { _, each in LabeledContent(each.name, value: describeDays(each.days)).lineLimit(1).type(.subheadline) }
                        if draft.dated.count > 6 { Footnote("and \(draft.dated.count - 6) more") }
                    } footer: { Footnote("Such as the day you leave. You pick that day again when using the template.") }
                }
            }
            .navigationTitle("Save as template").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        var data = draft.data
                        if task == nil, let known = state.data.templates.first(where: { $0.id == replaces }) { data.kind = known.data.kind }
                        if space.saveTemplate(name.trimmed, data, id: replaces.isEmpty ? nil : replaces) { dismiss() }
                    }
                    .disabled(name.trimmed.isEmpty)
                }
            }
        }
        .onAppear {
            guard name.isEmpty else { return }
            let origin = task == nil ? space.origin(of: project.id) : nil, original = state.data.templates.first { $0.id == origin?.template }
            (name, replaces, day) = (String((original?.name ?? task?.name ?? project.name).prefix(120)), original?.id ?? "", origin?.day)
            tasks = state.source(project: project, task: task)
        }
        // Completed ones are not at hand. Without a connection it's just the open ones.
        .task { if task == nil, let all: [Task] = await space.load("/templates/source/\(project.id)") { tasks = all } }
    }
}

/** Shown on a project that is only there to change a template. */
struct TemplateBanner: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.dismiss) private var dismiss
    let project: Project
    @State private var stopping = false

    var body: some View {
        if let template = space.edited(in: project.id) {
            VStack(alignment: .leading, spacing: 9) {
                Text("You’re editing the template “\(template.name)”.").type(.subheadline, .semibold)
                Text("Change this project as you like, then save it.\(template.data.hasDates ? " Dates count from \(formatLongDate(space.origin(of: project.id)?.day ?? ""))." : "")").type(.subheadline)
                HStack {
                    Button("Save") { if space.saveEdited(project) != nil { dismiss() } }.buttonStyle(.borderedProminent).tint(tones.fill).foregroundStyle(tones.onAccent)
                    Button("Cancel") { stopping = true }.buttonStyle(.bordered)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(14).background(tones.accentSoft, in: .rect(cornerRadius: 14)).listRowSeparator(.hidden)
            .alert("Stop editing “\(template.name)”?", isPresented: $stopping) {
                Button("Stop editing", role: .destructive) {
                    space.stopEditing(project)
                    dismiss()
                }
                Button("Cancel", role: .cancel) {}
            } message: { Text("Your changes to the template will be lost.") }
        } else if space.isLeftOver(project.id) {
            VStack(alignment: .leading, spacing: 9) {
                Text("The template that you were editing is gone.").type(.subheadline, .semibold)
                Text("You can go on with this as a project.").type(.subheadline)
                Button("Keep the project") { space.keepEdited(project) }.buttonStyle(.borderedProminent).tint(tones.fill).foregroundStyle(tones.onAccent)
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(14).background(tones.accentSoft, in: .rect(cornerRadius: 14)).listRowSeparator(.hidden)
        }
    }
}
