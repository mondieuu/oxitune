import Foundation

/// Sürüm denetimi: uygulamanın GitHub deposundaki "ios-v…" etiketli son sürüme bakar.
/// Sunucuya kullanıcıyla ilgili hiçbir bilgi gönderilmez.
enum Updates {
    static let repository = "mondieuu/oxitune"
    static let tagPrefix = "ios-v"

    static func latest() async -> (version: String, page: URL?)? {
        guard let url = URL(string: "https://api.github.com/repos/\(repository)/releases?per_page=30") else { return nil }
        var request = URLRequest(url: url)
        request.timeoutInterval = 15
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("Oxitune-iOS", forHTTPHeaderField: "User-Agent")
        guard let (data, response) = try? await URLSession.shared.data(for: request),
              (response as? HTTPURLResponse)?.statusCode == 200,
              let list = try? JSONSerialization.jsonObject(with: data) as? [Json] else { return nil }
        var best: (String, URL?)?
        for release in list where !release.bool("draft") && !release.bool("prerelease") {
            let tag = release.str("tag_name")
            guard tag.hasPrefix(tagPrefix) else { continue }
            let version = String(tag.dropFirst(tagPrefix.count))
            if best == nil || isNewer(version, than: best!.0) { best = (version, URL(string: release.str("html_url"))) }
        }
        // Henüz hiç iOS sürümü yayınlanmamışsa eldeki sürüm en yenisidir.
        return best.map { (version: $0.0, page: $0.1) } ?? (version: Build.version, page: nil)
    }

    /// "3.10" > "3.9" gibi sayısal karşılaştırma.
    static func isNewer(_ a: String, than b: String) -> Bool {
        let x = a.split(separator: ".").map { Int($0) ?? 0 }
        let y = b.split(separator: ".").map { Int($0) ?? 0 }
        for i in 0..<max(x.count, y.count) {
            let l = i < x.count ? x[i] : 0
            let r = i < y.count ? y[i] : 0
            if l != r { return l > r }
        }
        return false
    }
}
