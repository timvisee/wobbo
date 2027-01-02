import AuthenticationServices
import SwiftUI
import WobboCore

/** Asks for the server, and signs in there with the browser. */
struct WelcomeView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.webAuthenticationSession) private var browser
    @AppStorage("server") private var typed = ""
    @State private var busy = false
    @State private var removing = false
    @State private var error: String?
    /** A server without HTTPS, to ask about first. */
    @State private var unsafe: String?

    var body: some View {
        GeometryReader { area in ScrollView { VStack(spacing: 18) {
            Spacer()
            Face().frame(width: 96, height: 96)
            Text(model.isAdding ? "Add an account" : model.ended == nil ? "Welcome to Wobbo" : "Sign in again").font(.title.bold())
            Text(model.ended == nil || model.isAdding ? "Enter the address of your server. You sign in there with your browser." : "The session of \(model.ended!.email) ended.\(model.unsent > 0 ? " Changes that weren’t sent yet are still on this device." : "")").foregroundStyle(.secondary).multilineTextAlignment(.center)
            TextField("todo.example.com", text: $typed)
                .textFieldStyle(.roundedBorder)
                .keyboardType(.URL).textContentType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                .submitLabel(.go).onSubmit(begin)
                .accessibilityLabel("Address of your server").accessibilityIdentifier("server")
            if let error { Text(error).foregroundStyle(.red).multilineTextAlignment(.center).spoken(error) }
            Button(action: begin) {
                Group { if busy { ProgressView() } else { Text("Sign in") } }.frame(maxWidth: .infinity, minHeight: 28)
            }
            .buttonStyle(.borderedProminent).disabled(busy || typed.isEmpty).accessibilityIdentifier("sign-in")
            // Who adds an account or has to sign in again has a server.
            if !model.isAdding, model.ended == nil {
                HStack(spacing: 6) {
                    Text("No server yet?").foregroundStyle(.secondary)
                    Button("Try the demo") { typed = "demo.wobbo.app"; begin() }.buttonStyle(.borderless).fontWeight(.semibold).disabled(busy).accessibilityIdentifier("demo")
                }.font(.subheadline).frame(minHeight: 44)
            }
            if model.isAdding { Button("Cancel") { model.isAdding = false } } else if let ended = model.ended {
                ForEach(model.accounts.filter { $0.session != nil }, id: \.key) { other in Button("Open \(other.label(among: model.accounts))") { model.show(other.key) } }
                Button("Remove this account", role: .destructive) { removing = true }
                    .alert("Remove \(ended.email) from this iPhone?", isPresented: $removing) {
                        Button("Remove account", role: .destructive) { Job { await model.remove(ended.key) } }
                        Button("Cancel", role: .cancel) {}
                    } message: { if model.unsent > 0 { Text("Changes that weren’t sent yet will be lost.") } }
            }
            Spacer()
            Spacer()
        }
        .padding(28).frame(maxWidth: 460).frame(maxWidth: .infinity, minHeight: area.size.height)
        }.scrollBounceBehavior(.basedOnSize).scrollDismissesKeyboard(.interactively) }
        .background(alignment: .top) {
            let clock = localTime().split(separator: ":").compactMap { Double($0) }
            // Fades into the page, where the text is.
            LivelyLandscape(hour: clock[0] + clock[1] / 60, day: localDate(), fireworks: true).frame(height: 285)
                .mask { LinearGradient(stops: [.init(color: .black, location: 0.72), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom) }.ignoresSafeArea()
        }
        .onChange(of: model.ended, initial: true) { _, ended in if let ended, !model.isAdding { typed = ended.server } }
        .alert("This server doesn’t use HTTPS", isPresented: Binding(get: { unsafe != nil }, set: { if !$0 { unsafe = nil } }), presenting: unsafe) { address in
            Button("Continue anyway") { run { try await signIn(address) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Anyone on the way can read along, such as on the same Wi-Fi. Only continue on a network that you trust.")
        }
    }

    private func begin() {
        guard !typed.isEmpty else { return }
        run {
            let address = try await findServer(typed, userAgent: Device.userAgent).address
            if address.hasPrefix("https://") { try await signIn(address) } else { unsafe = address }
        }
    }

    private func signIn(_ address: String) async throws {
        let attempt = Attempt(server: address)
        let back = try await browser.authenticate(using: attempt.page(device: UIDevice.current.model, email: model.isAdding || model.ended?.server != address ? nil : model.ended?.email), callbackURLScheme: callbackScheme)
        guard let code = attempt.code(from: back) else { return error = "Signing in didn’t work. Please try again" }
        let (account, data) = try await Api.signIn(attempt, code: code, userAgent: Device.userAgent)
        try model.start(account, data)
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        error = nil
        Job {
            do { try await work() } catch let failure {
                // Closing the browser isn't a mistake.
                if (failure as? ASWebAuthenticationSessionError)?.code != .canceledLogin { error = failure.localizedDescription }
            }
            busy = false
        }
    }
}

/** The face of the icon, see `web/public/icon.svg`. */
struct Face: View {
    var body: some View {
        Canvas { context, size in
            context.scaleBy(x: size.width / 512, y: size.height / 512)
            let ink = GraphicsContext.Shading.color(Color(red: 0x43 / 255, green: 0x19 / 255, blue: 0x0F / 255))
            let line = StrokeStyle(lineWidth: 40, lineCap: .round, lineJoin: .round)
            context.fill(Path(roundedRect: CGRect(x: 0, y: 0, width: 512, height: 512), cornerRadius: 116), with: .color(Color(red: 1, green: 0xA5 / 255, blue: 0x66 / 255)))
            context.fill(Path(ellipseIn: CGRect(x: 138, y: 172, width: 68, height: 68)), with: ink)
            context.stroke(Path { path in
                path.move(to: CGPoint(x: 282, y: 206))
                path.addLine(to: CGPoint(x: 316, y: 240))
                path.addLine(to: CGPoint(x: 384, y: 164))
            }, with: ink, style: line)
            context.stroke(Path { path in
                path.move(to: CGPoint(x: 150, y: 316))
                path.addCurve(to: CGPoint(x: 362, y: 316), control1: CGPoint(x: 200, y: 390), control2: CGPoint(x: 312, y: 390))
            }, with: ink, style: line)
        }
        .accessibilityHidden(true)
    }
}
