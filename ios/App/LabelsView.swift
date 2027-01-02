import SwiftUI
import WobboCore

struct LabelsView: View {
    @Environment(Space.self) private var space
    @State private var editing: Edited?

    struct Edited: Identifiable {
        /** Nothing for a new one. */
        let name: String?
        var id: String { name ?? "" }
    }

    var body: some View {
        let state = space.state, counts = state.open.flatMap(\.labels).reduce(into: [String: Int]()) { $0[$1, default: 0] += 1 }
        PageForm {
            Section {
                ForEach(state.labels, id: \.self) { name in
                    Button { editing = Edited(name: name) } label: {
                        HStack {
                            LabelMark(name: name).frame(width: 24)
                            Text(name)
                            Spacer()
                            if state.label(name)?.favorite == true { Image(systemName: "star.fill").foregroundStyle(.secondary).accessibilityLabel("Favorite") }
                            Text("\(counts[name] ?? 0) open").type(.footnote).foregroundStyle(.secondary)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
                Button("New label", systemImage: "plus") { editing = Edited(name: nil) }.foregroundStyle(.tint)
            } footer: { Footnote("Add a label to a task by typing @name. Colors and favorites are just for you.") }
        }
        .navigationTitle("Labels").navigationBarTitleDisplayMode(.inline)
        .sheet(item: $editing) { LabelEditor(previous: $0.name) }
    }
}

struct LabelMark: View {
    @Environment(Space.self) private var space
    let name: String
    var body: some View { Image(systemName: "tag.fill").foregroundStyle(Color(rgb: projectColor(space.state.label(name)?.color ?? "gray"))) }
}

struct LabelEditor: View {
    @Environment(Space.self) private var space
    @Environment(\.tones) private var tones
    @Environment(\.dismiss) private var dismiss
    let previous: String?
    /** After it got another name, or nothing when it's deleted. */
    var changed: (String?) -> Void = { _ in }
    @State private var name = ""
    @State private var color = "gray"
    @State private var favorite = false
    @State private var deleting = false

    var body: some View {
        let clean = cleanLabel(name), exists = previous == nil && space.state.label(clean) != nil, joins = previous != nil && clean != previous && space.state.labels.contains(clean)
        NavigationStack {
            PageForm {
                Section {
                    TextField("Name", text: $name).textInputAutocapitalization(.never).autocorrectionDisabled()
                    // The other one keeps its own.
                    if !joins { Toggle("Favorite", isOn: $favorite) }
                } footer: {
                    if exists { Footnote("You have a label with this name.") } else if joins { Footnote("You already have “\(clean)”. All tasks with “\(previous!)” get that label instead, also for others in projects you share. This can’t be undone.") }
                    else if previous != nil, clean != previous { Footnote("Renames it on all tasks, also for others in projects you share.") }
                }
                if !joins { ColorGrid(color: color) { color = $0 ?? color } }
                if previous != nil { Button("Delete label", role: .destructive) { deleting = true }.foregroundStyle(tones.danger) }
            }
            .navigationTitle(previous == nil ? "New label" : "Edit label").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(joins ? "Join" : "Save") {
                        space.saveLabel(clean, color: color, favorite: favorite, previous: previous)
                        dismiss()
                        changed(clean)
                    }
                    .disabled(clean.isEmpty || exists)
                }
            }
            .alert("Delete @\(previous ?? "")?", isPresented: $deleting) {
                Button("Delete label", role: .destructive) {
                    space.deleteLabel(previous!)
                    dismiss()
                    changed(nil)
                }
                Button("Cancel", role: .cancel) {}
            } message: { Text("It’s taken off all tasks, also for others in projects you share. The tasks stay.") }
        }
        .presentationDetents([.medium, .large])
        .onAppear { if let previous, name.isEmpty { (name, color, favorite) = (previous, space.state.label(previous)?.color ?? "gray", space.state.label(previous)?.favorite ?? false) } }
    }
}

/** The tasks with a label. */
struct LabelPage: View {
    @Environment(Space.self) private var space
    @Environment(\.dismiss) private var dismiss
    @State var name: String
    @State private var editing = false

    var body: some View {
        let saved = space.state.label(name), isFavorite = saved?.favorite == true
        QueryView(page: .label, title: "@\(name)") { $0.open.filter { $0.labels.contains(name) } }
            .toolbar {
                ToolbarItemGroup(placement: .secondaryAction) {
                    Button(isFavorite ? "Remove from favorites" : "Add to favorites", systemImage: isFavorite ? "star.slash" : "star") { space.saveLabel(name, color: saved?.color ?? "gray", favorite: !isFavorite, previous: name) }
                    Button("Edit label", systemImage: "pencil") { editing = true }
                }
            }
            .sheet(isPresented: $editing) { LabelEditor(previous: name) { if let new = $0 { name = new } else { dismiss() } } }
    }
}
