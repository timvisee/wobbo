// Signing in happens on the website, in the browser. That works with everything
// that the server supports, such as single sign-on, and the app never sees a
// password. The browser returns with a code, see `src/app_sign_in.rs`.

import Foundation
#if canImport(CryptoKit)
import CryptoKit
#else
import Crypto
#endif

/** The browser returns to an address that starts with this. The same as for Android, see `web/src/lib/app-link.ts`. */
public let callbackScheme = "com.timvisee.wobbo"

/** Where a server may be, given what someone typed. HTTPS comes first, unless they asked for something else. */
public func serverAddresses(_ typed: String) -> [String] {
    var text = typed.trimmingCharacters(in: .whitespacesAndNewlines)
    while text.hasSuffix("/") { text.removeLast() }
    guard !text.contains(" ") else { return [] }
    let given = ["http://", "https://"].contains { text.lowercased().hasPrefix($0) }
    return (given ? [""] : ["https://", "http://"]).compactMap { scheme in
        guard let parts = URLComponents(string: scheme + text), let scheme = parts.scheme?.lowercased(), let host = parts.host?.lowercased(), !host.isEmpty else { return nil }
        let port = parts.port.flatMap { $0 == (scheme == "https" ? 443 : 80) ? nil : ":\($0)" } ?? ""
        return "\(scheme)://\(host.contains(":") && !host.hasPrefix("[") ? "[\(host)]" : host)\(port)"
    }
}

/** Look for a server. Throws an error that explains what is wrong. */
public func findServer(_ typed: String, userAgent: String) async throws -> (address: String, info: AuthInfo) {
    let addresses = serverAddresses(typed)
    guard !addresses.isEmpty else { throw ApiError("That isn’t an address. It looks like todo.example.com") }
    var last: ApiError?
    for address in addresses {
        do {
            let info = try await Api(server: address, session: nil, userAgent: userAgent).authInfo()
            if info.needsSetup { throw ApiError("This server isn’t set up yet. Open it in your browser first", status: 400) }
            if !info.app { throw ApiError("This server is too old for the app. It has to be updated first", status: 400) }
            return (address, info)
        } catch let error as ApiError where error.isUnreachable {
            last = error
        }
    }
    throw ApiError(last?.blocked == true ? "There is something else at this address, or it asks to sign in first" : "There is no Wobbo server at this address, or it can’t be reached")
}

/** Someone who goes to the browser to sign in. The verifier shows that it was us who asked, like PKCE. */
public struct Attempt: Sendable {
    public let server: String
    let state: String
    let verifier: String

    public init(server: String) {
        self.init(server: server, state: Attempt.random(), verifier: Attempt.random())
    }

    init(server: String, state: String, verifier: String) {
        self.server = server
        self.state = state
        self.verifier = verifier
    }

    var challenge: String { Attempt.encode(Data(SHA256.hash(data: Data(verifier.utf8)))) }

    /** The page to open. */
    public func page(device: String, email: String? = nil) -> URL {
        var parts = URLComponents(string: "\(server)/connect-app")!
        parts.queryItems = [URLQueryItem(name: "challenge", value: challenge), URLQueryItem(name: "state", value: state), URLQueryItem(name: "device", value: device)] + (email.map { [URLQueryItem(name: "email", value: $0)] } ?? [])
        // A plus means a space to others.
        parts.percentEncodedQuery = parts.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        return parts.url!
    }

    /** The code that the browser returned with, if that is for this attempt. */
    public func code(from url: URL) -> String? {
        guard url.scheme == callbackScheme, let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems else { return nil }
        func item(_ name: String) -> String? { items.first { $0.name == name }?.value }
        return item("state") == state ? item("code") : nil
    }

    private static func encode(_ data: Data) -> String {
        data.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    private static func random() -> String {
        // From the system, which is meant for keys too.
        var generator = SystemRandomNumberGenerator()
        return encode(Data((0..<32).map { _ in UInt8.random(in: .min ... .max, using: &generator) }))
    }
}
