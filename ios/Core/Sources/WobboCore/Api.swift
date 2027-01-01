// Talks to the server, see `web/src/lib/api.ts`.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

public struct ApiError: Error, LocalizedError, Sendable, Equatable {
    public let message: String
    /** Zero if the server could not be reached. */
    public let status: Int
    /** Something in between answered with a page, most likely to sign in. */
    public let blocked: Bool
    public var isUnreachable: Bool { status == 0 }
    public var errorDescription: String? { message }

    init(_ message: String, status: Int = 0, blocked: Bool = false) {
        self.message = message
        self.status = status
        self.blocked = blocked
    }
}

/** The server is closed for maintenance. */
let closedStatus = 503

/** Sends a request, such as over the network. Throws when there is no answer. */
public protocol Transport: Sendable {
    func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse)
}

struct Answer: Sendable {
    let body: Data
    let tag: String?
    let unchanged: Bool
    let cookies: String?
}

public struct Api: Sendable {
    /** Where it is, without a slash at the end. */
    public let server: String
    let session: String?
    let userAgent: String
    let transport: any Transport

    public init(server: String, session: String?, userAgent: String, transport: any Transport = Network()) {
        self.server = server
        self.session = session
        self.userAgent = userAgent
        self.transport = transport
    }

    public func authInfo() async throws -> AuthInfo { try await get("/auth") }
    public func snapshot() async throws -> Snapshot { try await get("/state") }

    /** Whether the server itself can be reached, apart from what was asked of it. */
    func isReachable() async -> Bool {
        do { _ = try await send("GET", "/auth", quick: true) } catch { return (error as? ApiError)?.isUnreachable == false }
        return true
    }

    /** Trade the code from the browser for a session, and see whose it is. */
    public static func signIn(_ attempt: Attempt, code: String, userAgent: String) async throws -> (account: Account, data: Snapshot) {
        let body: JSON = .object(["code": .string(code), "verifier": .string(attempt.verifier)])
        let answer = try await Api(server: attempt.server, session: nil, userAgent: userAgent).send("POST", "/auth/app/token", body)
        guard let session = sessionCookie(answer.cookies) else { throw ApiError("The server didn’t sign you in. Please try again", status: 500) }
        return try await signedIn(server: attempt.server, session: session, userAgent: userAgent)
    }

    public static func signedIn(server: String, session: String, userAgent: String) async throws -> (account: Account, data: Snapshot) {
        let data = try await Api(server: server, session: session, userAgent: userAgent).snapshot()
        guard let user = data.user else { throw ApiError("The server didn’t sign you in. Please try again", status: 500) }
        return (Account(server: server, userId: user.id, name: user.name, email: user.email, session: session), data)
    }

    static func sessionCookie(_ header: String?) -> String? {
        // Several cookies become one header, separated by commas.
        for part in (header ?? "").split(whereSeparator: { $0 == ";" || $0 == "," }) {
            let text = part.trimmingCharacters(in: .whitespaces)
            if text.hasPrefix("session="), text.count > 8 { return String(text.dropFirst(8)) }
        }
        return nil
    }

    func get<T: Decodable>(_ path: String) async throws -> T { try Api.decode(await send("GET", path).body) }

    static func decode<T: Decodable>(_ data: Data) throws -> T {
        do { return try JSONDecoder().decode(T.self, from: data) } catch { throw ApiError("The server gave an answer that the app doesn’t understand", status: 500) }
    }

    func request(_ method: String, _ path: String) throws -> URLRequest {
        guard let url = URL(string: "\(server)/api\(path)") else { throw ApiError(unreachable) }
        var request = URLRequest(url: url)
        request.httpMethod = method
        request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
        if let session { request.setValue("session=\(session)", forHTTPHeaderField: "Cookie") }
        return request
    }

    /** Send a request, on behalf of a specific user if given. `at` is when it was done, if that is a while ago. */
    func send(_ method: String, _ path: String, _ body: JSON? = nil, user: String? = nil, at: Int64? = nil, known: String? = nil, quick: Bool = false) async throws -> Answer {
        var request = try request(method, path)
        if let body {
            request.httpBody = try JSONEncoder().encode(body)
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        if let user { request.setValue(user, forHTTPHeaderField: "x-wobbo-user") }
        if let known { request.setValue(known, forHTTPHeaderField: "If-None-Match") }
        if let at, now() - at > 5000 { request.setValue("\(now() - at)", forHTTPHeaderField: "x-wobbo-ago") }
        request.timeoutInterval = quick ? 6 : 20
        let data: Data, response: HTTPURLResponse
        do {
            (data, response) = try await transport.send(request)
        } catch is CancellationError {
            throw CancellationError()
        } catch let error as URLError where error.code == .cancelled {
            throw CancellationError()
        } catch {
            throw ApiError(unreachable)
        }
        // Something else answered, such as a proxy while the server is down.
        guard response.value(forHTTPHeaderField: "x-wobbo") != nil else {
            let page = response.value(forHTTPHeaderField: "Content-Type")?.contains("html") == true
            throw ApiError(unreachable, blocked: (300..<400).contains(response.statusCode) || (response.statusCode < 300 && page))
        }
        if (200..<300).contains(response.statusCode) || response.statusCode == 304 {
            return Answer(body: data, tag: response.value(forHTTPHeaderField: "ETag"), unchanged: response.statusCode == 304, cookies: response.value(forHTTPHeaderField: "Set-Cookie"))
        }
        // Not all errors come with an explanation.
        let reason = (try? JSONDecoder().decode(Fields.self, from: data))?["error"]?.text
        throw ApiError(reason ?? "Something went wrong (\(response.statusCode))", status: response.statusCode)
    }

    #if !canImport(FoundationNetworking)
    /** Hear about changes until the connection is lost. The server says something every now and then, also when nothing changes. */
    func listen(_ opened: @MainActor () -> Void, _ changed: @MainActor () -> Void) async throws {
        var request = try request("GET", "/events")
        request.setValue("text/event-stream", forHTTPHeaderField: "Accept")
        request.timeoutInterval = 90
        let (bytes, answer) = try await connections.bytes(for: request)
        guard let response = answer as? HTTPURLResponse, response.statusCode == 200, response.value(forHTTPHeaderField: "x-wobbo") != nil else { throw ApiError(unreachable) }
        await opened()
        // Only messages without a name are about changes. Lines that are empty are left out here.
        var named = false
        for try await line in bytes.lines {
            if line.hasPrefix("event:") { named = true }
            else if line.hasPrefix("data:") {
                if !named { await changed() }
                named = false
            }
        }
    }
    #endif
}

public struct Network: Transport {
    public init() {}
    public func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) {
        let (data, answer) = try await connections.data(for: request)
        guard let response = answer as? HTTPURLResponse else { throw ApiError(unreachable) }
        return (data, response)
    }
}

private let unreachable = "Can’t reach the server"

private let connections: URLSession = {
    let settings = URLSessionConfiguration.ephemeral
    settings.urlCache = nil
    // Each account sends its own.
    settings.httpCookieStorage = nil
    settings.httpShouldSetCookies = false
    return URLSession(configuration: settings, delegate: NoRedirects(), delegateQueue: nil)
}()

/** Our server never does that, so this leads to the login page of something else. */
private final class NoRedirects: NSObject, URLSessionTaskDelegate, Sendable {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
        completionHandler: @escaping @Sendable (URLRequest?) -> Void
    ) { completionHandler(nil) }
}
