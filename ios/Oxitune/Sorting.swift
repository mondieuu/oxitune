import Foundation

/// Liste içindeki sıralama. Yalnızca görünümü değiştirir; listenin sunucudaki sırası aynı kalır.
enum Sort: String, CaseIterable {
    case listOrder = "ListOrder", newest = "Newest", title = "Title", artist = "Artist", album = "Album", duration = "Duration"
}

/// Büyük/küçük harf ve aksan farkını yok sayar: "Şarkı" ile "sarki" aynı olur.
/// Android'deki ile aynı adımlar: NFD'ye aç, birleşen işaretleri sil, yerelden bağımsız küçült, ı → i.
func fold(_ text: String) -> String {
    var scalars = String.UnicodeScalarView()
    for scalar in text.decomposedStringWithCanonicalMapping.unicodeScalars {
        switch scalar.properties.generalCategory {
        case .nonspacingMark, .spacingMark, .enclosingMark: continue
        default: scalars.append(scalar)
        }
    }
    return String(scalars).lowercased().replacingOccurrences(of: "ı", with: "i")
}

/// Aranan her kelime metnin içinde geçiyorsa true; boş arama hepsiyle eşleşir.
func matches(_ query: String, _ text: String) -> Bool {
    if query.isBlank { return true }
    let folded = fold(text)
    return fold(query).split(separator: " ").allSatisfy { folded.contains($0) }
}

extension Track {
    func matches(_ query: String) -> Bool { Oxitune.matches(query, "\(title) \(artist) \(album)") }
}

extension Array where Element == Track {
    func sortedFor(_ sort: Sort) -> [Track] {
        switch sort {
        case .listOrder: return self
        case .newest: return reversed()
        case .title: return stableSorted { fold($0.title) } by: { $0 < $1 }
        case .artist: return stableSorted { [fold($0.artist), fold($0.title)] } by: { $0.lexicographicallyPrecedes($1) }
        case .album: return stableSorted { [fold($0.album), fold($0.title)] } by: { $0.lexicographicallyPrecedes($1) }
        case .duration: return stableSorted { $0.duration } by: { $0 < $1 }
        }
    }
}

extension Array {
    /// Anahtarı her öğe için bir kez hesaplar; eşit anahtarlarda ilk sırayı korur.
    func stableSorted<Key>(_ key: (Element) -> Key, by less: (Key, Key) -> Bool) -> [Element] {
        enumerated().map { ($0.offset, key($0.element), $0.element) }
            .sorted { less($0.1, $1.1) || (!less($1.1, $0.1) && $0.0 < $1.0) }
            .map { $0.2 }
    }
}
