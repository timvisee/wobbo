// The account itself: how to sign in, and where someone is.

import SwiftUI
import WobboCore

/** A setting with what it's for, and something to change it. */
struct SettingRow<Trailing: View>: View {
    @Environment(\.tones) private var tones
    @Environment(\.dynamicTypeSize) private var size
    let title: String
    let about: String
    @ViewBuilder let trailing: Trailing

    var body: some View {
        // Large text leaves no room next to it.
        let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout())
        layout {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                Footnote(about)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            trailing.buttonStyle(.borderless).foregroundStyle(tones.accent)
        }
    }
}

struct ErrorText: View {
    @Environment(\.tones) private var tones
    let text: String?
    init(_ text: String?) { self.text = text }
    var body: some View { if let text, !text.isEmpty { Text(text).type(.footnote).foregroundStyle(tones.danger).spoken(text) } }
}

extension View {
    /** Says what shows up by itself. */
    func spoken(_ text: String) -> some View { onChange(of: text, initial: true) { AccessibilityNotification.Announcement(text).post() } }
}

/** A sheet with fields, and a button that asks the server. */
struct AskSheet<Content: View>: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Space.self) private var space
    let title: String
    let button: String
    var isReady = true
    var isDangerous = false
    /** What to send. Gets what came back. */
    let ask: (method: String, path: String, body: Fields)
    var done: (Fields) -> Void = { _ in }
    @ViewBuilder let content: Content
    @State private var error: String?
    @State private var busy = false

    var body: some View {
        NavigationStack {
            PageForm {
                content
                if let error { ErrorText(error) }
                Button(role: isDangerous ? .destructive : nil, action: send) { if busy { ProgressView() } else { Text(button) } }.disabled(!isReady || busy)
            }
            .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
    }

    private func send() {
        busy = true
        error = nil
        Job {
            if let result = await space.request(ask.method, ask.path, ask.body, refused: { error = $0 }) {
                dismiss()
                done(result)
            }
            busy = false
        }
    }
}

struct AccountView: View {
    @Environment(\.tones) private var tones
    @Environment(\.openURL) private var openURL
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @State private var auth: AuthInfo?
    @State private var sessions: [Session]?
    @State private var codesLeft: CodesLeft?
    @State private var naming = false
    @State private var name = ""
    @State private var leaving = false
    @State private var sheet: Sheet?

    private struct CodesLeft: Decodable { let codes_left: Int }
    private enum Sheet: Identifiable {
        case email, password, setUp, newCodes, turnOff, codes([String]), delete
        var id: String { String(describing: self) }
    }

    @State private var deletingDemo = false

    var body: some View {
        if let user = space.state.user {
            PageForm {
                Section {
                    HStack(spacing: 14) {
                        Avatar(id: user.id, name: user.name, size: 48)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(user.name).type(.headline)
                            Footnote(user.email + (user.isAdmin ? ", administrator" : ""))
                        }
                    }
                }
                if user.demoUntil != nil { DemoDevices(email: user.email) }
                Section {
                    SettingRow(title: "Name", about: "Shown to people you share projects with") { Button("Change") { (name, naming) = (user.name, true) }.accessibilityLabel("Change name") }
                }
                if user.demoUntil == nil, let auth {
                    Section {
                        if auth.passwordLogin {
                            if user.hasPassword { SettingRow(title: "Email address", about: "You sign in with it, and others use it to share projects with you") { Button("Change") { sheet = .email }.accessibilityLabel("Change email address") } }
                            SettingRow(title: "Password", about: user.hasPassword ? "Choose a new one when someone may know it" : "Choose one to sign in without single sign-on too") { Button(user.hasPassword ? "Change" : "Choose") { sheet = .password }.accessibilityLabel(user.hasPassword ? "Change password" : "Choose a password") }
                            if user.hasPassword { twoStep(user.twoStep) }
                        }
                        // That has to end up in the browser anyway.
                        if let sso = auth.sso { SettingRow(title: "Single sign-on", about: user.hasSso ? "Your account is connected to \(sso)" : "Connect your account to sign in with \(sso)") { Button("On the website") { openURL(URL(string: "\(space.account.server)/settings/account")!) } } }
                    } header: { Text("Signing in") }
                }
                devices
                Section {
                    SettingRow(title: "Sign out", about: "On this iPhone only") { Button("Sign out") { leaving = true }.accessibilityLabel("Sign out on this iPhone") }
                    SettingRow(title: "Delete account", about: user.demoUntil == nil ? "For good, with everything that only you use" : "For good, with everything in it") { Button("Delete", role: .destructive) { if user.demoUntil == nil { sheet = .delete } else { deletingDemo = true } }.foregroundStyle(tones.danger) }
                }
            }
            .deletesDemo($deletingDemo)
            .loads("/auth", into: $auth).loads("/me/sessions", into: $sessions)
            .refreshable { await space.synchronize() }
            .navigationTitle("Account").navigationBarTitleDisplayMode(.inline)
            .alert("Name", isPresented: $naming) {
                TextField("Name", text: $name)
                Button("Cancel", role: .cancel) {}
                Button("Save") { if !name.trimmed.isEmpty { ask("PATCH", "/me", ["name": .string(name.trimmed)], told: "Name saved") } }.disabled(name.trimmed.isEmpty)
            }
            .signsOut($leaving)
            .sheet(item: $sheet) { sheet in
                switch sheet {
                case .email: EmailSheet(current: user.email)
                case .password: PasswordSheet(has: user.hasPassword)
                case .setUp: TwoStepSheet()
                case .newCodes: ConfirmSheet(title: "New backup codes", text: "Your current backup codes stop working.", button: "Create new codes", path: "/me/two-step/codes") { show($0) }
                case .turnOff: ConfirmSheet(title: "Turn off two-step sign-in?", text: "From then on your password is enough to sign in.", button: "Turn off", path: "/me/two-step/off") { _ in space.tell("Two-step sign-in is off") }
                case .codes(let codes): NavigationStack { CodesPage(codes: codes, button: "Done") { self.sheet = nil }.navigationTitle("Backup codes").navigationBarTitleDisplayMode(.inline) }.interactiveDismissDisabled()
                case .delete: DeleteSheet()
                }
            }
        }
    }

    private func ask(_ method: String, _ path: String, _ body: Fields? = nil, told: String) { Job { if await space.request(method, path, body) != nil { space.tell(told) } } }

    /** After the sheet that asked for them is gone. */
    private func show(_ codes: [String]) {
        Job {
            try? await Job.sleep(for: .milliseconds(600))
            sheet = .codes(codes)
        }
    }

    @ViewBuilder private func twoStep(_ isOn: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Two-step sign-in")
            Footnote(isOn ? "On. After your password, signing in takes a code from your authenticator app." : "Also ask for a code from an app when you sign in with your password. Then knowing your password isn’t enough.")
            if isOn, let left = codesLeft?.codes_left, left < 3 {
                Text("\(left == 0 ? "You have no backup codes left." : "\(left) backup \(left == 1 ? "code" : "codes") left.") Create new ones, or you can’t get in without your authenticator app.").type(.footnote).foregroundStyle(tones.soon)
            }
            HStack(spacing: 22) {
                if isOn {
                    Button("New backup codes") { sheet = .newCodes }
                    Button("Turn off") { sheet = .turnOff }
                } else { Button("Set up") { sheet = .setUp } }
            }
            .buttonStyle(.borderless).foregroundStyle(tones.accent).padding(.top, 2)
        }
        .task(id: "\(isOn) \(space.connection.loads)") { if isOn { codesLeft = await space.load("/me/two-step", keep: false) } }
    }

    private var devices: some View {
        Section {
            ForEach(sessions ?? []) { session in
                let device = describeDevice(session.userAgent)
                HStack(spacing: 12) {
                    Image(systemName: device.isMobile ? "iphone" : "desktopcomputer").foregroundStyle(tones.muted).frame(width: 26)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(device.name)
                        HStack(spacing: 4) {
                            if session.current { Footnote("This device") } else if now() - session.lastUsedAt < 300_000 { Footnote("Active now") } else { Footnote("Last active \(ago(session.lastUsedAt, now: now(), today: space.state.today))") }
                            Footnote("· Signed in \(inText(localDate(ms: session.createdAt), today: space.state.today))")
                        }
                        .lineLimit(1)
                    }
                    Spacer()
                    if !session.current { Button("Sign out") { end(session, device.name) }.accessibilityLabel("Sign out \(device.name)").buttonStyle(.borderless).foregroundStyle(tones.accent) }
                }
            }
            if let sessions, sessions.count > 2 { Button("Sign out all other devices") { Job { if await space.request("DELETE", "/me/sessions") != nil { self.sessions?.removeAll { !$0.current }; space.tell("Other devices are signed out") } } } }
        } header: { Text("Devices") } footer: { Footnote("Everywhere you are signed in. Don’t recognize one? Sign it out\(space.state.user?.demoUntil == nil ? ", and choose a new password" : "").") }
    }

    private func end(_ session: Session, _ name: String) {
        Job {
            guard await space.request("DELETE", "/me/sessions/\(session.id)") != nil else { return }
            withAnimation { sessions?.removeAll { $0.id == session.id } }
            space.tell("\(name) is signed out")
        }
    }
}

/** Asks first, and mentions what would get lost. */
private struct SignsOut: ViewModifier {
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model
    @Binding var leaving: Bool
    @State private var asking = false

    func body(content: Content) -> some View {
        content.onChange(of: leaving) {
            guard leaving else { return }
            leaving = false
            Job {
                // What was just changed may only need a moment.
                if space.hasChanges, space.connection.online {
                    space.releaseChanges()
                    Job { await space.synchronize() }
                    for _ in 0..<30 where space.hasChanges { try? await Job.sleep(for: .milliseconds(100)) }
                }
                asking = true
            }
        }
        .alert("Sign out?", isPresented: $asking) {
            Button("Sign out", role: .destructive) { Job { await model.remove(space.account.key) } }
            Button("Cancel", role: .cancel) {}
        } message: {
            if space.hasChanges { Text(space.connection.waiting == 1 ? "1 change wasn’t sent yet, and will be lost." : "\(space.connection.waiting) changes weren’t sent yet, and will be lost.") }
            else { Text("This removes everything of this account from this iPhone.") }
        }
    }
}
extension View {
    func signsOut(_ leaving: Binding<Bool>) -> some View { modifier(SignsOut(leaving: leaving)) }
}

private struct EmailSheet: View {
    @Environment(Space.self) private var space
    let current: String
    @State private var email = ""
    @State private var password = ""

    var body: some View {
        AskSheet(
            title: "Email address", button: "Save email address", isReady: !email.trimmed.isEmpty && email.trimmed != current && !password.isEmpty,
            ask: ("POST", "/me/email", ["email": .string(email.trimmed), "password": .string(password)]), done: { space.tell($0["confirm"]?.flag == true ? "Open the link that was sent to \(email.trimmed) to confirm it" : "Email address saved") }
        ) {
            TextField("Email address", text: $email).keyboardType(.emailAddress).textContentType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled()
            SecureField("Your password, to confirm", text: $password).textContentType(.password)
        }
        .onAppear { email = current }
    }
}

private struct PasswordSheet: View {
    @Environment(Space.self) private var space
    let has: Bool
    @State private var current = ""
    @State private var password = ""
    @State private var again = ""
    @State private var revoke = false

    var body: some View {
        AskSheet(
            title: "Password", button: "Save password", isReady: !password.isEmpty && again == password && (!has || !current.isEmpty),
            ask: ("POST", "/me/password", ["current": .string(current), "password": .string(password), "revoke_keys": .bool(revoke)]), done: { _ in space.tell("Password saved, other devices are signed out") }
        ) {
            Section {
                if has { SecureField("Current password", text: $current).textContentType(.password) }
                SecureField("New password", text: $password).textContentType(.newPassword)
                SecureField("New password, again", text: $again).textContentType(.newPassword)
                if !again.isEmpty, again.count >= password.count, again != password { ErrorText("These are not the same") }
            } footer: { Footnote("Saving a new password signs out your other devices. A few random words work well, like “lamp tulip orbit”.") }
            Toggle(isOn: $revoke) {
                Text("Someone else got into my account")
                Footnote(revoke ? "Also turns off what they could still use: API keys and webhooks, guest links, invites and wall displays, the calendar link, syncing and ntfy. You can set it up again later." : "Also close every other way in")
            }
        }
    }
}

private func codes(in result: Fields) -> [String] { result["codes"]?.items?.compactMap(\.text) ?? [] }

private struct ConfirmSheet: View {
    let title: String
    let text: String
    let button: String
    let path: String
    let done: ([String]) -> Void
    @State private var password = ""
    @State private var code = ""

    var body: some View {
        AskSheet(title: title, button: button, isReady: !password.isEmpty && !code.trimmed.isEmpty, ask: ("POST", path, ["password": .string(password), "code": .string(code.trimmed)]), done: { done(codes(in: $0)) }) {
            Section {
                SecureField("Your password, to confirm", text: $password).textContentType(.password)
                TextField("Code from your app, or a backup code", text: $code).textContentType(.oneTimeCode).textInputAutocapitalization(.never).autocorrectionDisabled()
            } header: { Text(text).textCase(nil) }
        }
    }
}

private struct CodesPage: View {
    @Environment(Space.self) private var space
    let codes: [String]
    let button: String
    let done: () -> Void
    @State private var saved = false

    var body: some View {
        PageForm {
            Section {
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) { ForEach(codes, id: \.self) { Text($0).font(.body.monospaced()) } }.textSelection(.enabled)
                CopyButton(title: "Copy", text: codes.joined(separator: "\n"))
                ShareLink("Share", item: codes.joined(separator: "\n"))
            } header: { Text("Without your authenticator app you can only sign in with one of these codes. Each works once. Save them in a password manager, they aren’t shown again.").textCase(nil) }
            Section {
                Toggle("I saved these codes", isOn: $saved)
                Button(button, action: done).disabled(!saved)
            }
        }
    }
}

private struct TwoStepSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(Space.self) private var space
    private enum Step { case confirm, scan, save, test }
    @State private var step = Step.confirm
    @State private var password = ""
    @State private var secret = ""
    @State private var backup: [String] = []
    @State private var code = ""
    @State private var error: String?

    var body: some View {
        NavigationStack {
            Group {
                switch step {
                case .confirm:
                    PageForm {
                        Section { SecureField("Your password, to confirm", text: $password).textContentType(.password) } header: { Text("You need an authenticator app, or a password manager that has one.").textCase(nil) }
                        ErrorText(error)
                        Button("Continue") {
                            ask("POST", ["password": .string(password)]) { result in
                                (secret, backup, password, step) = (result["secret"]?.text ?? "", codes(in: result), "", .scan)
                            }
                        }
                        .disabled(password.isEmpty)
                    }
                case .scan:
                    PageForm {
                        Section {
                            // In groups, as a long word would get a hyphen that isn't part of it.
                            Text(stride(from: 0, to: secret.count, by: 4).map { String(secret.dropFirst($0).prefix(4)) }.joined(separator: " ")).font(.body.monospaced())
                            Button("Open my app", systemImage: "arrow.up.forward.app") { if let address { openURL(address) } }
                            CopyButton(title: "Copy key", text: secret)
                        } header: { Text("Add Wobbo to your authenticator app, or copy this key into it.").textCase(nil) }
                        Button("Continue") { step = .save }
                    }
                case .save: CodesPage(codes: backup, button: "Continue") { step = .test }
                case .test:
                    PageForm {
                        Section { TextField("Code", text: $code).keyboardType(.numberPad).textContentType(.oneTimeCode) } header: { Text("Enter the code that your app shows now, to check that it works.").textCase(nil) }
                        ErrorText(error)
                        Button("Turn on") {
                            ask("PUT", ["code": .string(code.trimmed)]) { _ in
                                dismiss()
                                space.tell("Two-step sign-in is on")
                            }
                        }
                        .disabled(code.trimmed.isEmpty)
                    }
                }
            }
            .navigationTitle("Two-step sign-in").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .interactiveDismissDisabled(step != .confirm)
    }

    private var address: URL? {
        func clean(_ text: String) -> String { text.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "" }
        let name = clean(space.state.data.server.name)
        return URL(string: "otpauth://totp/\(name):\(clean(space.state.user?.email ?? ""))?secret=\(secret)&issuer=\(name)")
    }

    private func ask(_ method: String, _ body: Fields, _ done: @escaping (Fields) -> Void) {
        error = nil
        Job { if let result = await space.request(method, "/me/two-step", body, refused: { error = $0 }) { done(result) } }
    }
}

private struct DeleteSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(Space.self) private var space
    @Environment(AppModel.self) private var model

    private struct Preview: Decodable {
        struct Passed: Decodable { let name, to: String }
        let last_admin, needs_password: Bool
        let projects, open_tasks: Int
        let passed_on: [Passed]
    }
    @State private var preview: Preview?
    @State private var missing = false
    @State private var typed = ""

    var body: some View {
        let email = space.state.user?.email ?? ""
        Group {
            if let preview, !preview.last_admin {
                AskSheet(
                    title: "Delete your account?", button: "Delete my account", isReady: preview.needs_password ? !typed.isEmpty : typed.trimmed.lowercased() == email.lowercased(), isDangerous: true,
                    ask: ("POST", "/me/delete", preview.needs_password ? ["password": .string(typed)] : ["email": .string(typed.trimmed)]), done: { _ in Job { await model.remove(space.account.key) } }
                ) {
                    Section {
                        Text("Your inbox\(preview.projects > 0 ? " and \(preview.projects) \(preview.projects == 1 ? "project" : "projects") that only you use" : "") will be gone, with \(preview.open_tasks) open \(preview.open_tasks == 1 ? "task" : "tasks") and everything you completed there.")
                        if !preview.passed_on.isEmpty { Text("Projects that you share go to someone else in them:\n" + preview.passed_on.map { "• \($0.name) to \($0.to)" }.joined(separator: "\n")) }
                        Text("Links, displays, API keys and webhooks that you made stop working. This can’t be undone.")
                    }
                    if preview.needs_password { SecureField("Your password, to confirm", text: $typed).textContentType(.password) }
                    else { TextField("Type \(email) to confirm", text: $typed).keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled() }
                }
            } else {
                NavigationStack {
                    PageForm {
                        if preview != nil {
                            Text("You are the only administrator, so nobody could look after this server anymore. Make someone else administrator first.")
                            Button("Go to people") { openURL(URL(string: "\(space.account.server)/admin/people")!) }
                        } else if missing { Text("This isn’t possible while offline.") } else { ProgressView().frame(maxWidth: .infinity) }
                    }
                    .navigationTitle("Delete your account?").navigationBarTitleDisplayMode(.inline)
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
                }
            }
        }
        .task {
            preview = await space.load("/me/delete", keep: false)
            missing = preview == nil
        }
    }
}
