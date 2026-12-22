import Foundation

/// Akıllı liste: şarkılar kurallara göre kitaplıktan süzülür, kitaplık değiştikçe kendiliğinden güncellenir.
/// Yalnızca bu telefonda durur; Jellyfin'de böyle bir liste türü yoktur.
struct RuleList: Codable, Hashable, Identifiable {
    enum Field: String, Codable, CaseIterable {
        case artist, album, title, genre, yearFrom, yearTo, favorite, notFavorite, playedAtLeast, neverPlayed, addedWithin, longerThan, shorterThan

        enum Input { case text, genre, number, none }

        var input: Input {
            switch self {
            case .artist, .album, .title: return .text
            case .genre: return .genre
            case .yearFrom, .yearTo, .playedAtLeast, .addedWithin, .longerThan, .shorterThan: return .number
            case .favorite, .notFavorite, .neverPlayed: return .none
            }
        }

        var defaultNumber: Int {
            switch self {
            case .yearFrom: return 2010
            case .yearTo: return 2009
            case .playedAtLeast: return 5
            case .addedWithin: return 30
            case .longerThan: return 5
            case .shorterThan: return 3
            default: return 0
            }
        }
    }

    enum Order: String, Codable, CaseIterable { case title, artist, newest, mostPlayed, recentlyPlayed }

    struct Rule: Codable, Hashable, Identifiable {
        var id = UUID()
        var field = Field.genre
        var text = ""
        var number = 0

        /// Metin bekleyip boş bırakılan kural yok sayılır.
        var isReady: Bool {
            switch field.input {
            case .text, .genre: return !text.isBlank
            case .number, .none: return true
            }
        }
    }

    var id = "rule:" + UUID().uuidString
    var name = ""
    var matchAll = true
    var rules = [Rule()]
    var order = Order.title
    var limit = 0 // 0 = sınırsız

    func tracks(from songs: [Track], favorites: Set<String>) -> [Track] {
        let active = rules.filter(\.isReady)
        var recent: [Int: String] = [:]
        for rule in active where rule.field == .addedWithin {
            recent[rule.number] = Self.stamp.string(from: Date().addingTimeInterval(-Double(rule.number) * 86400))
        }
        func test(_ rule: Rule, _ t: Track) -> Bool {
            switch rule.field {
            case .artist: return matches(rule.text, t.artist)
            case .album: return matches(rule.text, t.album)
            case .title: return matches(rule.text, t.title)
            case .genre: return t.genre == rule.text
            case .yearFrom: return t.year > 0 && t.year >= rule.number
            case .yearTo: return t.year > 0 && t.year <= rule.number
            case .favorite: return favorites.contains(t.id)
            case .notFavorite: return !favorites.contains(t.id)
            case .playedAtLeast: return t.played >= rule.number
            case .neverPlayed: return t.played == 0
            case .addedWithin: return !t.added.isEmpty && t.added >= recent[rule.number] ?? ""
            case .longerThan: return t.duration > Double(rule.number) * 60
            case .shorterThan: return t.duration > 0 && t.duration < Double(rule.number) * 60
            }
        }
        let found = active.isEmpty ? songs : songs.filter { track in
            matchAll ? active.allSatisfy { test($0, track) } : active.contains { test($0, track) }
        }
        let sorted: [Track]
        switch order {
        case .title: sorted = found.sortedFor(.title)
        case .artist: sorted = found.sortedFor(.artist)
        case .newest: sorted = found.stableSorted({ $0.added }, by: >)
        case .mostPlayed: sorted = found.stableSorted({ $0.played }, by: >)
        case .recentlyPlayed: sorted = found.filter { !$0.lastPlayed.isEmpty }.stableSorted({ $0.lastPlayed }, by: >)
        }
        return limit > 0 ? Array(sorted.prefix(limit)) : sorted
    }

    /// Jellyfin tarihleri "2024-05-01T12:34:56.0000000Z" biçimindedir; aynı düzende yazılan tarihler metin olarak karşılaştırılabilir.
    private static let stamp = ISO8601DateFormatter()
}

/// Çalma listelerini gruplayan klasör. Yalnızca bu telefonda durur; listeler sunucuda olduğu gibi kalır.
struct Folder: Codable, Hashable, Identifiable {
    var id = "folder:" + UUID().uuidString
    var name: String
    var lists: [String] = []
}
