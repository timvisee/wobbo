// Templates of projects and tasks. Dates in them count from a day, such as the day
// you leave for a packing list, which is picked when using the template. See
// `web/src/lib/templates.ts`.

import Foundation

public struct Template: Codable, Equatable, Sendable, Identifiable {
    /** Empty for an example. */
    public let id: String
    public var name: String
    public var data: TemplateData
}

/** Leaving something out means the default. */
public struct TemplateTask: Codable, Equatable, Sendable {
    public var content: String
    public var description = ""
    public var priority = 4
    public var labels: [String] = []
    public var dueTime: String?
    public var recurrence: String?
    public var assigneeId: String?
    public var turns: [String] = []
    /** When it is due, in days from the day. */
    public var day: Int?
    /** Until when it is hidden, in days from the day. */
    public var wait: Int?
    /** Position in the list of the task that it waits for. */
    public var after: Int?
    /** What its ID was, if others have a link to it. */
    public var was: String?
    /** Position in the list of sections. */
    public var section: Int?
    /** Position in the list of tasks, always an earlier one. */
    public var parent: Int?

    enum CodingKeys: String, CodingKey { case content, description, priority, labels, recurrence, turns, day, wait, after, was, section, parent, dueTime = "due_time", assigneeId = "assignee_id" }

    init(_ content: String, day: Int? = nil, recurrence: String? = nil, section: Int? = nil) { (self.content, self.day, self.recurrence, self.section) = (content, day, recurrence, section) }

    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        content = try fields.value(.content, or: "")
        description = try fields.value(.description, or: "")
        priority = try fields.value(.priority, or: 4)
        labels = try fields.value(.labels, or: [])
        dueTime = try fields.decodeIfPresent(String.self, forKey: .dueTime)
        recurrence = try fields.decodeIfPresent(String.self, forKey: .recurrence)
        assigneeId = try fields.decodeIfPresent(String.self, forKey: .assigneeId)
        turns = try fields.value(.turns, or: [])
        day = try fields.decodeIfPresent(Int.self, forKey: .day)
        wait = try fields.decodeIfPresent(Int.self, forKey: .wait)
        after = try fields.decodeIfPresent(Int.self, forKey: .after)
        was = try fields.decodeIfPresent(String.self, forKey: .was)
        section = try fields.decodeIfPresent(Int.self, forKey: .section)
        parent = try fields.decodeIfPresent(Int.self, forKey: .parent)
    }

    public func encode(to encoder: Encoder) throws {
        var fields = encoder.container(keyedBy: CodingKeys.self)
        try fields.encode(content, forKey: .content)
        if !description.isEmpty { try fields.encode(description, forKey: .description) }
        if priority != 4 { try fields.encode(priority, forKey: .priority) }
        if !labels.isEmpty { try fields.encode(labels, forKey: .labels) }
        if !turns.isEmpty { try fields.encode(turns, forKey: .turns) }
        for (key, text) in [(CodingKeys.dueTime, dueTime), (.recurrence, recurrence), (.assigneeId, assigneeId), (.was, was)] { try fields.encodeIfPresent(text, forKey: key) }
        for (key, number) in [(CodingKeys.day, day), (.wait, wait), (.after, after), (.section, section), (.parent, parent)] { try fields.encodeIfPresent(number, forKey: key) }
    }
}

public struct TemplateData: Codable, Equatable, Sendable {
    public var version = 1
    /** `project` or `task`. */
    public var kind = "project"
    public var color = "gray"
    public var layout = "list"
    /** Without a picture. */
    public var look: Look?
    public var sections: [String] = []
    public var tasks: [TemplateTask] = []

    public var hasDates: Bool { tasks.contains { $0.day != nil || $0.wait != nil } }

    enum CodingKeys: String, CodingKey { case version, kind, color, layout, look, sections, tasks }
    init(kind: String = "project", color: String = "gray", layout: String = "list", look: Look? = nil, sections: [String] = [], tasks: [TemplateTask] = []) {
        (self.kind, self.color, self.layout, self.look, self.sections, self.tasks) = (kind, color, layout, look, sections, tasks)
    }

    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        version = try fields.value(.version, or: 1)
        kind = try fields.value(.kind, or: "project")
        color = try fields.value(.color, or: "gray")
        layout = try fields.value(.layout, or: "list")
        look = try fields.decodeIfPresent(Look.self, forKey: .look)
        sections = try fields.value(.sections, or: [])
        tasks = try fields.value(.tasks, or: [])
    }

    public func encode(to encoder: Encoder) throws {
        var fields = encoder.container(keyedBy: CodingKeys.self)
        try fields.encode(version, forKey: .version)
        try fields.encode(kind, forKey: .kind)
        try fields.encode(color, forKey: .color)
        try fields.encode(layout, forKey: .layout)
        try fields.encodeIfPresent(look.map { $0.fields.filter { $1 != .null } }, forKey: .look)
        try fields.encode(sections, forKey: .sections)
        try fields.encode(tasks, forKey: .tasks)
    }
}

/** What a task got from a template that is being changed. */
public struct Given: Codable, Equatable, Sendable {
    var day: Int?
    var assigneeId: String?
    var turns: [String] = []
    var dueDate: String?

    // The same as the other apps, as the server keeps it for all of them.
    enum CodingKeys: String, CodingKey { case day, turns, assigneeId = "assignee_id", dueDate = "due_date" }
    init(day: Int?, assigneeId: String?, turns: [String], dueDate: String?) { (self.day, self.assigneeId, self.turns, self.dueDate) = (day, assigneeId, turns, dueDate) }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        day = try fields.decodeIfPresent(Int.self, forKey: .day)
        assigneeId = try fields.decodeIfPresent(String.self, forKey: .assigneeId)
        turns = try fields.decodeIfPresent([String].self, forKey: .turns) ?? []
        dueDate = try fields.decodeIfPresent(String.self, forKey: .dueDate)
    }
    var json: JSON { ["day": day.map { JSON($0) } ?? .null, "assignee_id": JSON(assigneeId), "turns": .array(turns.map { .string($0) }), "due_date": JSON(dueDate)] }
}

/** What the server remembers about a project that is only there to change a template. */
public struct Editing: Codable, Equatable, Sendable {
    let template: String
    let day: String
    var given: [String: Given]

    init(template: String, day: String, given: [String: Given]) { (self.template, self.day, self.given) = (template, day, given) }
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        template = try fields.decode(String.self, forKey: .template)
        day = try fields.decode(String.self, forKey: .day)
        given = try fields.decodeIfPresent([String: Given].self, forKey: .given) ?? [:]
    }
    var json: JSON { ["template": .string(template), "day": .string(day), "given": .object(given.mapValues(\.json))] }
}

/** What the tasks of a template got, from what was sent for each. */
private func givenTo(_ template: TemplateData, _ inputs: [Fields]) -> [String: Given] {
    Dictionary(zip(template.tasks, inputs).map { task, input in (input["id"]!.text!, Given(day: task.day, assigneeId: task.assigneeId, turns: task.turns, dueDate: input["due_date"]?.text)) }) { $1 }
}

/** Which template a project was made from or is there to change. Remembered on this device. */
public struct Origin: Codable, Equatable, Sendable {
    public let template: String
    public let day: String
    /** The project is only there to change the template. */
    public var editing = false
    /** The server knows that too, so it decides until when. */
    var told: Bool?
    /** By task. */
    var given: [String: Given] = [:]
}

/** Make a template, with dates relative to a day. Changing one keeps what was given, unless that changed. */
func snapshot(_ project: Project?, _ sections: [ProjectSection], _ tasks: [Task], day: String, given: [String: Given] = [:]) -> TemplateData {
    let included = Set(tasks.map(\.id))
    let children = Dictionary(grouping: tasks.sorted { $0.position < $1.position }) { task in task.parentId.flatMap { included.contains($0) ? $0 : nil } ?? "" }
    var result: [TemplateTask] = [], indexes: [String: Int] = [:]
    func add(_ task: Task, _ parent: Int?) {
        let from = given[task.id]
        var item = TemplateTask(task.content)
        (item.description, item.priority, item.labels, item.dueTime, item.recurrence, item.parent) = (task.description, task.priority, task.labels, task.dueTime, task.recurrence, parent)
        // Others have no access to the project that is only there to change it.
        item.assigneeId = task.assigneeId ?? from?.assigneeId
        item.turns = !task.turns.isEmpty ? task.turns : task.recurrence == nil ? [] : from?.turns ?? []
        // A repeating task got the first day that fits, which isn't the one in the template.
        if let due = task.dueDate { item.day = from?.dueDate == due ? from?.day ?? daysBetween(day, due) : daysBetween(day, due) }
        item.wait = task.waitUntil.map { daysBetween(day, $0) }
        if parent == nil { item.section = sections.firstIndex { $0.id == task.sectionId } }
        result.append(item)
        let index = result.count - 1
        indexes[task.id] = index
        for child in children[task.id] ?? [] { add(child, index) }
    }
    for task in children[""] ?? [] { add(task, nil) }
    for task in tasks { if let other = task.waitsFor, let after = indexes[other], let index = indexes[task.id] { result[index].after = after } }
    let texts = result.map { "\($0.content)\n\($0.description)" }.filter { $0.contains("?task=") }
    if !texts.isEmpty { for (id, index) in indexes where texts.contains(where: { $0.contains("?task=\(id)") }) { result[index].was = id } }
    return TemplateData(kind: project == nil ? "task" : "project", color: project?.color ?? "gray", layout: project?.layout ?? "list", look: project?.look?.withoutImage(), sections: sections.map(\.name), tasks: result)
}

/** The day that dates most likely count from: that of the task, or the last one. */
func suggestDay(_ tasks: [Task], single: Bool) -> String? {
    let dated = tasks.filter { $0.dueDate != nil }, ids = Set(tasks.map(\.id))
    if single, let day = tasks.first(where: { $0.parentId == nil || !ids.contains($0.parentId!) })?.dueDate { return day }
    return dated.filter { $0.recurrence == nil }.compactMap(\.dueDate).max() ?? dated.compactMap(\.dueDate).min()
}

/** The first day to use a template for without anything being due already. */
public func firstDay(_ data: TemplateData, today: String) -> String { addDays(today, max(0, data.tasks.map { -($0.day ?? 0) }.max() ?? 0)) }

/** The first day on or after a date that fits how a task repeats. */
func fit(_ rule: String?, _ date: String) -> String {
    let parts = ruleParts(rule ?? ""), byDay = parts["BYDAY"], month = parts["BYMONTHDAY"].flatMap { Int($0) }
    func fits(_ date: String) -> Bool {
        if let byDay {
            guard let nth = Int(byDay.dropLast(2)) else { return byDay.split(separator: ",").contains { $0 == dayCodes[weekday(date)] } }
            return dayCodes.firstIndex(of: String(byDay.suffix(2))).map { date == nthWeekday(date, nth, $0) } ?? true
        }
        guard let month, parts["FREQ"] == "MONTHLY" else { return true }
        return dayOf(date) == (month < 0 ? daysInMonth(date) : min(month, daysInMonth(date)))
    }
    return (0..<36).lazy.map { addDays(date, $0) }.first(where: fits) ?? date
}

public func dateOf(_ task: TemplateTask, on day: String) -> String? { task.day.map { fit(task.recurrence, addDays(day, $0)) } }

/** The tasks to add for a template, parents first. */
func expand(_ data: TemplateData, on day: String, projectId: String, sections: [String], people: [String], newId: () -> String) -> [Fields] {
    let ids = data.tasks.map { _ in newId() }
    let became = Dictionary(zip(data.tasks, ids).compactMap { task, id in task.was.map { ($0, id) } }) { $1 }
    func at<T>(_ list: [T], _ index: Int?) -> T? { index.flatMap { list.indices.contains($0) ? list[$0] : nil } }
    return data.tasks.enumerated().map { i, item in
        var input: Fields = ["id": .string(ids[i]), "content": .string(relink(item.content, became)), "project_id": .string(projectId), "due_date": JSON(dateOf(item, on: day))]
        if !item.description.isEmpty { input["description"] = .string(relink(item.description, became)) }
        if item.priority != 4 { input["priority"] = JSON(item.priority) }
        if !item.labels.isEmpty { input["labels"] = JSON(item.labels) }
        if let time = item.dueTime { input["due_time"] = .string(time) }
        if let rule = item.recurrence { input["recurrence"] = .string(rule) }
        if let person = item.assigneeId, people.contains(person) { input["assignee_id"] = .string(person) }
        if !item.turns.isEmpty, item.turns.allSatisfy(people.contains) { input["turns"] = JSON(item.turns) }
        if let parent = at(ids, item.parent) { input["parent_id"] = .string(parent) } else { input["section_id"] = JSON(at(sections, item.section)) }
        if let wait = item.wait { input["wait_until"] = .string(addDays(day, wait)) }
        if let after = at(ids, item.after) { input["waits_for"] = .string(after) }
        return input
    }
}

func plural(_ count: Int, _ word: String) -> String { "\(count) \(word)\(count == 1 ? "" : "s")" }

/** Such as “3 days before”. */
public func describeDays(_ days: Int) -> String {
    if days == 0 { return "on the day" }
    let n = abs(days)
    return "\(n % 7 == 0 ? plural(n / 7, "week") : plural(n, "day")) \(days < 0 ? "before" : "after")"
}

public func describe(_ data: TemplateData) -> String {
    if data.kind == "task" { return data.tasks.count > 1 ? "A task with \(plural(data.tasks.count - 1, "subtask"))" : "A task" }
    return plural(data.tasks.count, "task") + (data.sections.isEmpty ? "" : ", \(plural(data.sections.count, "section"))")
}

/** What a template of a project or task would have. */
public struct Draft: Sendable {
    public let data: TemplateData
    /** That dates count from, if there are any. */
    public let day: String?
    public let dated: [(name: String, days: Int)]
}

extension Overview {
    /** Everything to choose from: a task with its subtasks, or all of a project. */
    public func source(project: Project, task: Task?) -> [Task] { task.map { [$0] + data.below($0.id) } ?? data.tasks.filter { $0.projectId == project.id && !isPutAway($0) } }

    public func draft(_ tasks: [Task], project: Project, task: Task?, day: String?) -> Draft {
        let day = day ?? suggestDay(tasks, single: task != nil)
        var data = snapshot(project, task == nil ? sections(of: project.id) : [], tasks, day: day ?? today)
        if task != nil { data.kind = "task" }
        return Draft(data: data, day: day, dated: tasks.filter { $0.dueDate != nil }.sorted(by: byDate).map { ($0.name, daysBetween(day ?? today, $0.dueDate!)) })
    }
}

extension Space {
    private func saveStep(_ template: Template) -> Step {
        let body = (try? JSONDecoder().decode(JSON.self, from: JSONEncoder().encode(template.data))) ?? .null
        return Step(method: "PUT", path: "/templates/\(template.id)", body: ["name": .string(template.name), "data": body], name: template.name) { before in
            var data = before
            data.templates = (data.templates.filter { $0.id != template.id } + [template]).sorted { $0.name.lowercased() < $1.name.lowercased() }
            return data
        }
    }
    private func deleteStep(_ id: String) -> Step {
        Step(method: "DELETE", path: "/templates/\(id)") { before in
            var data = before
            data.templates.removeAll { $0.id == id }
            return data
        }
    }

    /** Save a new template, or over the one with this ID. Returns whether that is possible. */
    @discardableResult public func saveTemplate(_ name: String, _ data: TemplateData, id: String? = nil) -> Bool {
        let all = state.data.templates, previous = all.first { $0.id == id }
        func size(_ data: TemplateData) -> Int { (try? JSONEncoder().encode(data))?.count ?? 0 }
        // What the server takes, see templates.rs.
        if data.tasks.count > 2000 || size(data) > 500_000 {
            tell("This is too much for a template", error: true)
            return false
        }
        if size(data) + all.filter({ $0.id != id }).reduce(0, { $0 + size($1.data) }) > 2_000_000 {
            tell("There is no room for more templates, delete one first", error: true)
            return false
        }
        let saved = Template(id: previous?.id ?? newId(), name: name, data: data)
        change([saveStep(saved)])
        tell("Template “\(name)” \(previous == nil ? "saved" : "updated")") { [weak self] in
            guard let self else { return }
            change([previous.map(saveStep) ?? deleteStep(saved.id)])
        }
        return true
    }

    public func deleteTemplate(_ template: Template) {
        change([deleteStep(template.id)])
        tell("Template deleted") { [weak self] in
            guard let self else { return }
            change([saveStep(template)])
        }
    }

    /** Add what is in a template, to a project or as a new one with a name. Returns the project it ends up in. */
    @discardableResult public func useTemplate(_ template: Template, on day: String, name: String? = nil, projectId: String? = nil) -> String {
        let id = use(template.data, on: day, name: name, projectId: projectId, quiet: false).id
        if name != nil, !template.id.isEmpty { setOrigin(id, Origin(template: template.id, day: day)) }
        return id
    }

    private func use(_ template: TemplateData, on day: String, name: String?, projectId: String?, quiet: Bool, editing: String? = nil) -> (id: String, inputs: [Fields]) {
        let data = state.data
        var project = name.map { Project(id: newId(), name: $0, ownerId: state.me, color: template.color, layout: template.layout) }
        project?.look = template.look
        let target = project?.id ?? projectId ?? data.inbox?.id ?? ""
        // Join sections that are there already.
        let existing = project == nil ? data.sectionsOf(target) : []
        let start = afterLast(project == nil ? data.allSectionsOf(target).map(\.position) : [])
        var added: [ProjectSection] = []
        let sections = template.sections.map { title in
            if let known = existing.first(where: { $0.name.lowercased() == title.lowercased() }) { return known.id }
            added.append(ProjectSection(id: newId(), projectId: target, name: title, position: start + Double(added.count)))
            return added.last!.id
        }
        let people = project == nil && state.isShared(target) ? state.members(of: target).map(\.id) : []
        let inputs = expand(template, on: day, projectId: target, sections: sections, people: people, newId: newId), at = now()
        project?.editing = editing.map { Editing(template: $0, day: day, given: givenTo(template, inputs)) }
        var body: Fields = [
            "project": nil, "project_id": .string(target), "sections": .array(added.map { ["id": .string($0.id), "name": .string($0.name)] }),
            "tasks": .array(inputs.map { .object($0.filter { $0.key != "project_id" } + ["at": .int(at)]) }),
        ]
        if let project {
            body["project"] = .object(["id": .string(project.id), "name": .string(project.name), "color": .string(project.color), "layout": .string(project.layout)] + (project.look.map { ["look": .object($0.fields)] } ?? [:]) + (project.editing.map { ["editing": $0.json] } ?? [:]))
        }
        change("POST", "/templates/use", body, name: name ?? template.tasks.first?.content) { before in
            var data = project.map { before.adding($0) } ?? before
            data.sections += added
            return data.adding(inputs, at: at)
        }
        if !quiet {
            tell(project.map { "“\($0.name)” created" } ?? (inputs.count == 1 ? "Task added" : "\(inputs.count) tasks added")) { [weak self] in
                guard let self else { return }
                if let project { return delete(project) }
                change(inputs.filter { $0["parent_id"] == nil }.compactMap { $0["id"]?.text }.map { id in Step(method: "DELETE", path: "/tasks/\(id)") { $0.removing(id) } } + added.map { section in
                    Step(method: "DELETE", path: "/sections/\(section.id)") { before in
                        var data = before
                        data.sections.removeAll { $0.id == section.id }
                        return data
                    }
                })
            }
        }
        return (target, inputs)
    }

    /** Make a project of a template, to change it and save it again. */
    public func editTemplate(_ template: Template, on day: String? = nil) -> String {
        // Go on with it when that was started before.
        if let open = state.data.projects.first(where: { project in origin(of: project.id).map { $0.editing && $0.template == template.id } ?? false }) { return open.id }
        let day = day ?? firstDay(template.data, today: state.today)
        let (id, inputs) = use(template.data, on: day, name: String("\(template.name) (template)".prefix(120)), projectId: nil, quiet: true, editing: template.id)
        setOrigin(id, Origin(template: template.id, day: day, editing: true, given: givenTo(template.data, inputs)))
        return id
    }

    /** The template that a project is only there to change. */
    public func edited(in projectId: String) -> Template? { origin(of: projectId).flatMap { origin in origin.editing ? state.data.templates.first { $0.id == origin.template } : nil } }

    /** Whether it was for a template that is gone by now. */
    public func isLeftOver(_ projectId: String) -> Bool { origin(of: projectId)?.editing == true && edited(in: projectId) == nil }

    /** Go on with it as a normal project. */
    public func keepEdited(_ project: Project) {
        setOrigin(project.id, nil)
        if project.editing != nil { update(project, ["editing": .null]) }
    }

    /** Someone can have kept the project on another device. */
    func followOrigins(_ loaded: Snapshot) {
        for (id, origin) in origins where origin.editing {
            guard let project = loaded.projects.first(where: { $0.id == id }) else { continue }
            var next = origin
            if project.editing != nil { next.told = true } else if origin.told == true { next.editing = false }
            if next != origin { setOrigin(id, next) }
        }
    }

    public func stopEditing(_ project: Project) {
        discard(project)
        setOrigin(project.id, nil)
    }

    /** Save what the project is by now. Without success, the project stays. */
    public func saveEdited(_ project: Project) -> Template? {
        guard let origin = origin(of: project.id), var template = edited(in: project.id) else { return nil }
        var next = snapshot(project, state.sections(of: project.id), state.data.tasks.filter { $0.projectId == project.id && !$0.isDone }, day: origin.day, given: origin.given)
        next.kind = template.data.kind
        if next != template.data, !saveTemplate(template.name, next, id: template.id) { return nil }
        stopEditing(project)
        template.data = next
        return template
    }
}

// Examples, to get an idea of what templates are for. Each line is a task, with
// when it is due and how it repeats.

private func example(_ name: String, _ color: String, _ sections: [(String, [String])]) -> Template {
    let tasks = sections.enumerated().flatMap { index, section in
        section.1.map { line in
            let parts = line.split(separator: "|").map(String.init)
            return TemplateTask(parts[0], day: parts.count > 1 ? Int(parts[1]) : nil, recurrence: parts.count > 2 ? parts[2] : nil, section: index)
        }
    }
    return Template(id: "", name: name, data: TemplateData(color: color, sections: sections.map(\.0), tasks: tasks))
}

public let exampleTemplates = [
    example("Packing list", "blue", [
        ("Before leaving", ["Check passports and tickets|-14", "Ask someone to water the plants|-7", "Do the laundry|-2", "Empty the fridge|-1", "Take out the trash|0"]),
        ("Clothes", ["Underwear and socks", "Shirts", "Something warm", "Rain jacket", "Swimwear"]),
        ("Toiletries", ["Toothbrush and toothpaste", "Medicine", "Sunscreen"]),
        ("Hand luggage", ["Passport", "Wallet", "Chargers", "Headphones", "Something to read"]),
    ]),
    example("Moving house", "orange", [
        ("Weeks before", ["Book movers or a van|-42", "Collect boxes|-35", "Arrange internet for the new place|-28", "Pack what you rarely use|-21", "Pass on the new address|-14"]),
        ("Last week", ["Pack the kitchen|-3", "Defrost the freezer|-2", "Pack a bag for the first night|-1"]),
        ("Moving day", ["Read the meters|0", "Hand over the keys|0"]),
        ("After", ["Set up the beds|0", "Change the address on documents|7", "Recycle the boxes|14"]),
    ]),
    example("Weekly cleaning", "teal", [
        ("Every week", ["Vacuum the floors|0|FREQ=WEEKLY", "Clean the bathroom|0|FREQ=WEEKLY", "Clean the kitchen|1|FREQ=WEEKLY", "Change the towels|1|FREQ=WEEKLY"]),
        ("Now and then", ["Change the bed sheets|0|FREQ=WEEKLY;INTERVAL=2;FLEX=1", "Clean the fridge|7|FREQ=MONTHLY;FLEX=1", "Wash the windows|14|FREQ=MONTHLY;INTERVAL=3;FLEX=1"]),
    ]),
]
