// Makes a task of what another app shares.

import SwiftUI
import UIKit
import UniformTypeIdentifiers
import WobboCore

final class ShareController: UIViewController {
    override func viewDidLoad() {
        super.viewDidLoad()
        let close = { [weak self] in self?.extensionContext?.completeRequest(returningItems: nil) ?? () }
        Job {
            let text = await received()
            let page = UIHostingController(rootView: ShareView(given: text, close: close))
            addChild(page)
            page.view.frame = view.bounds
            page.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            view.addSubview(page.view)
            page.didMove(toParent: self)
        }
    }

    /** An address often comes along with a title. */
    private func received() async -> String {
        var parts: [String] = []
        for item in extensionContext?.inputItems.compactMap({ $0 as? NSExtensionItem }) ?? [] {
            parts += [item.attributedTitle?.string, item.attributedContentText?.string].compactMap { $0 }
            for file in item.attachments ?? [] {
                if file.hasItemConformingToTypeIdentifier(UTType.url.identifier) { if let url = try? await file.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL, !url.isFileURL { parts.append(url.absoluteString) } }
                else if file.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) { if let text = try? await file.loadItem(forTypeIdentifier: UTType.plainText.identifier) as? String { parts.append(text) } }
            }
        }
        // Some repeat the title in the text.
        var kept: [String] = []
        for part in parts.map({ $0.trimmingCharacters(in: .whitespacesAndNewlines) }) where !part.isEmpty && !kept.contains(where: { $0.contains(part) }) { kept = kept.filter { !part.contains($0) } + [part] }
        return kept.joined(separator: " ")
    }
}

private struct ShareView: View {
    let given: String
    let close: () -> Void
    @State private var accounts: [Account] = []
    @State private var key = ""
    @State private var state: Overview?
    @State private var loaded = false
    @State private var text = ""
    @State private var about = ""
    @State private var project = ""
    /** Each line of a list as a task. */
    @State private var separate = true
    @State private var busy = false
    @State private var error = ""
    @FocusState private var typing: Bool

    private var lines: [String] { linesIn(text) }
    private var isList: Bool { lines.count > 1 && separate }

    var body: some View {
        NavigationStack {
            Group {
                if let state { form(state) } else if loaded { ContentUnavailableView("Not signed in", systemImage: "person.crop.circle", description: Text("Open Wobbo and sign in first.")) } else { ProgressView() }
            }
            .navigationTitle("Add task").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: close) }
                ToolbarItem(placement: .confirmationAction) { if busy { ProgressView() } else { Button("Add", action: add).disabled(state == nil || text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) } }
            }
        }
        .task {
            accounts = Vault.load().filter { $0.session != nil }
            key = accounts.first { $0.key == Home.current }?.key ?? accounts.first?.key ?? ""
            text = given
            await load()
        }
        .onChange(of: key) { Job { await load() } }
    }

    private func form(_ state: Overview) -> some View {
        let parsed = parse(text, state.context(projectId: project.isEmpty ? nil : project))
        return Form {
            Section {
                TextField("Task", text: $text, axis: .vertical).lineLimit(1...8).focused($typing).accessibilityIdentifier("shared-text")
                if !isList { TextField("Description", text: $about, axis: .vertical).lineLimit(1...4) }
                if lines.count > 1 { Toggle("Add \(lines.count) tasks", isOn: $separate) }
            } footer: {
                if !error.isEmpty { Text(error).foregroundStyle(.red) } else if !isList, !parsed.matches.isEmpty { Text("Understood: \(parsed.matches.map(\.text).joined(separator: ", "))") }
            }
            Section {
                Picker("Project", selection: $project) { ForEach(state.activeProjects) { Text($0.name).tag($0.id) } }
                if accounts.count > 1 { Picker("Account", selection: $key) { ForEach(accounts, id: \.key) { Text($0.label(among: accounts)).tag($0.key) } } }
            }
        }
    }

    private func load() async {
        guard let account = accounts.first(where: { $0.key == key }) else { return loaded = true }
        state = await lookIn(account, Home.storage(key), userAgent: Device.userAgent, patience: 0)
        project = state?.activeProjects.first?.id ?? ""
        loaded = true
    }

    private func add() {
        guard let account = accounts.first(where: { $0.key == key }), let state else { return }
        let storage = Home.storage(key)
        let inputs: [Fields] = (isList ? lines : [text.replacingOccurrences(of: "\n", with: " ")]).map { line in
            let parsed = parse(line, state.context(projectId: project))
            // A list is meant as it is written.
            var input = isList || parsed.content.isEmpty ? ["content": .string(line)] : parsed.fields
            if input["project_id"] == nil { input["project_id"] = .string(project) }
            if case .string(let name) = input["content"] { input["content"] = .string(fitting(name)) }
            if !isList, !about.isEmpty { input["description"] = .string(about) }
            return input
        }
        do { for input in inputs { try storage.leave(Errand(.add(input))) } } catch { return self.error = "This iPhone is full, so it wasn’t added" }
        busy = true
        Job {
            // When this doesn't work now, the app sends it later.
            _ = await lookIn(account, storage, userAgent: Device.userAgent, patience: 5)
            close()
        }
    }
}
