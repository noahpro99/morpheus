import Foundation

/// The seeded homeserver the workflow started, driven over its client API by the tests: a person on another device (bob), and rooms
/// made before the app signs in. Everything the app shows is still read from the screen.
enum Homeserver {
    static let base = "http://localhost:8008"

    @discardableResult
    static func call(_ method: String, _ path: String, _ body: [String: Any]? = nil, token: String? = nil) -> [String: Any] {
        guard let url = URL(string: base + path) else { return [:] }
        var request = URLRequest(url: url)
        request.httpMethod = method
        if let body { request.httpBody = try? JSONSerialization.data(withJSONObject: body) }
        if let token { request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization") }
        let done = DispatchSemaphore(value: 0)
        nonisolated(unsafe) var result: [String: Any] = [:]
        URLSession.shared.dataTask(with: request) { data, _, _ in
            result = (data.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any]) ?? [:]
            done.signal()
        }.resume()
        done.wait()
        return result
    }

    static func login(_ user: String) -> String {
        let body: [String: Any] = ["type": "m.login.password", "identifier": ["type": "m.id.user", "user": user], "password": "\(user)-pass-1"]
        return call("POST", "/_matrix/client/v3/login", body)["access_token"] as? String ?? ""
    }

    /// The direct chat of alice and bob (seeded: `m.direct`).
    static func directRoom(token: String, of user: String = "bob") -> String {
        let data = call("GET", "/_matrix/client/v3/user/@\(user):localhost/account_data/m.direct", token: token)
        return ((data["@alice:localhost"] as? [String])?.first) ?? ""
    }

    /// A message, optionally with HTML (`formatted_body`), sent as `token`'s user.
    static func say(_ text: String, html: String? = nil, room: String, token: String) {
        var body: [String: Any] = ["msgtype": "m.text", "body": text]
        if let html {
            body["format"] = "org.matrix.custom.html"
            body["formatted_body"] = html
        }
        call("PUT", "/_matrix/client/v3/rooms/\(room)/send/m.room.message/ui\(UUID().uuidString)", body, token: token)
    }

    /// An end-to-end encrypted channel of the seeded server, made as alice.
    static func encryptedChannel(named name: String, token: String) -> String {
        let made = call("POST", "/_matrix/client/v3/createRoom", [
            "name": name, "preset": "public_chat",
            "initial_state": [["type": "m.room.encryption", "state_key": "", "content": ["algorithm": "m.megolm.v1.aes-sha2"]]],
        ], token: token)
        let room = made["room_id"] as? String ?? ""
        let joined = call("GET", "/_matrix/client/v3/joined_rooms", token: token)["joined_rooms"] as? [String] ?? []
        for id in joined {
            let create = call("GET", "/_matrix/client/v3/rooms/\(id)/state/m.room.create", token: token)
            let name = call("GET", "/_matrix/client/v3/rooms/\(id)/state/m.room.name", token: token)["name"] as? String
            if create["type"] as? String == "m.space", name == "Test Server" {
                call("PUT", "/_matrix/client/v3/rooms/\(id)/state/m.space.child/\(room)", ["via": ["localhost"]], token: token)
                call("PUT", "/_matrix/client/v3/rooms/\(room)/state/m.space.parent/\(id)", ["via": ["localhost"], "canonical": true], token: token)
            }
        }
        return room
    }

    /// The events of a room as the server stores them (newest first): their `type` and `content`.
    static func events(room: String, token: String) -> [[String: Any]] {
        call("GET", "/_matrix/client/v3/rooms/\(room)/messages?dir=b&limit=20", token: token)["chunk"] as? [[String: Any]] ?? []
    }
}
