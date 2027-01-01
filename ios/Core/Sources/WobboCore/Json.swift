// Changes are sent as JSON with only the fields that change.

import Foundation

public enum JSON: Codable, Sendable, Equatable {
    case null, bool(Bool), int(Int64), double(Double), string(String), array([JSON]), object(Fields)

    public init(from decoder: Decoder) throws {
        let value = try decoder.singleValueContainer()
        if value.decodeNil() { self = .null }
        else if let it = try? value.decode(Bool.self) { self = .bool(it) }
        else if let it = try? value.decode(Int64.self) { self = .int(it) }
        else if let it = try? value.decode(Double.self) { self = .double(it) }
        else if let it = try? value.decode(String.self) { self = .string(it) }
        else if let it = try? value.decode([JSON].self) { self = .array(it) }
        else { self = .object(try value.decode(Fields.self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var value = encoder.singleValueContainer()
        switch self {
        case .null: try value.encodeNil()
        case .bool(let it): try value.encode(it)
        case .int(let it): try value.encode(it)
        case .double(let it): try value.encode(it)
        case .string(let it): try value.encode(it)
        case .array(let it): try value.encode(it)
        case .object(let it): try value.encode(it)
        }
    }

    // What isn't there becomes null.
    public init(_ text: String?) { self = text.map(JSON.string) ?? .null }
    public init(_ number: Int64?) { self = number.map(JSON.int) ?? .null }
    public init(_ number: Int) { self = .int(Int64(number)) }
    public init(_ flag: Bool) { self = .bool(flag) }
    public init(_ texts: [String]) { self = .array(texts.map(JSON.string)) }

    public var text: String? { if case .string(let it) = self { it } else { nil } }
    public var flag: Bool? { if case .bool(let it) = self { it } else { nil } }
    public var number: Int? { if case .int(let it) = self { Int(it) } else if case .double(let it) = self { Int(it) } else { nil } }
    public var fields: Fields? { if case .object(let it) = self { it } else { nil } }
    public var items: [JSON]? { if case .array(let it) = self { it } else { nil } }
}

public typealias Fields = [String: JSON]

extension JSON: ExpressibleByDictionaryLiteral {
    public init(dictionaryLiteral elements: (String, JSON)...) { self = .object(Dictionary(elements) { $1 }) }
}

extension JSON: ExpressibleByStringLiteral, ExpressibleByIntegerLiteral, ExpressibleByBooleanLiteral, ExpressibleByNilLiteral {
    public init(stringLiteral value: String) { self = .string(value) }
    public init(integerLiteral value: Int64) { self = .int(value) }
    public init(booleanLiteral value: Bool) { self = .bool(value) }
    public init(nilLiteral: ()) { self = .null }
}

func + (a: Fields, b: Fields) -> Fields { a.merging(b) { $1 } }

/** What can be sent as an object, and changed by some of its fields. */
protocol Changeable: Codable {}
extension Changeable {
    func with(_ input: Fields) -> Self {
        guard let data = try? JSONEncoder().encode(self), let fields = try? JSONDecoder().decode(Fields.self, from: data),
              let changed = try? JSONEncoder().encode(fields + input) else { return self }
        return (try? JSONDecoder().decode(Self.self, from: changed)) ?? self
    }
}

extension KeyedDecodingContainer {
    /** Older servers leave out what they don't know, which isn't an error. */
    func value<T: Decodable>(_ key: Key, or usual: T) throws -> T { try decodeIfPresent(T.self, forKey: key) ?? usual }
}
