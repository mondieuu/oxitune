import Foundation
import Observation

/// Uygulama dili. system: telefon Türkçeyse Türkçe, değilse İngilizce.
enum Language: String, CaseIterable {
    case system = "System", turkish = "Turkish", english = "English"
}

/// Seçili dili tutar; dil değişince S'yi okuyan ekranlar kendiliğinden yenilenir.
@Observable final class LanguageState {
    static let shared = LanguageState()
    var language: Language = .system
}

/// Ekranda görünen bütün metinler; her satırda Türkçesi ve İngilizcesi yan yana.
enum S {
    static var language: Language {
        get { LanguageState.shared.language }
        set { LanguageState.shared.language = newValue }
    }

    private static func t(_ tr: String, _ en: String) -> String {
        let turkish: Bool
        switch language {
        case .system: turkish = (Locale.preferredLanguages.first ?? "").hasPrefix("tr")
        case .turkish: turkish = true
        case .english: turkish = false
        }
        return turkish ? tr : en
    }

    // Giriş
    static var slogan: String { t("Müziğin, her yerde.", "Your music, everywhere.") }
    static var username: String { t("Kullanıcı adı", "Username") }
    static var password: String { t("Parola", "Password") }
    static var serverAddress: String { t("Sunucu adresi", "Server address") }
    static var hideServer: String { t("Sunucu adresini gizle", "Hide server address") }
    static var signIn: String { t("Giriş Yap", "Sign In") }
    static var enterServer: String { t("Sunucu adresini gir.", "Enter the server address.") }
    static var enterCredentials: String { t("Kullanıcı adı ve parolanı gir.", "Enter your username and password.") }
    static var signInFailed: String { t("Giriş yapılamadı.", "Couldn't sign in.") }

    // Ana ekran
    static var myMusic: String { t("Müziğim", "My Music") }
    static var searchHint: String { t("Parça veya sanatçı ara", "Search songs or artists") }
    static var clear: String { t("Temizle", "Clear") }
    static var noResults: String { t("Sonuç bulunamadı.", "No results.") }
    static var loading: String { t("Yükleniyor…", "Loading…") }
    static var retry: String { t("Tekrar Dene", "Try Again") }
    static var newList: String { t("Yeni Liste", "New Playlist") }
    static var noPlaylists: String { t("Henüz çalma listen yok.\nYeni Liste ile ilkini oluştur.", "You have no playlists yet.\nCreate one with New Playlist.") }

    // Çalma listesi
    static var newPlaylistTitle: String { t("Yeni Çalma Listesi", "New Playlist") }
    static var playlistName: String { t("Liste adı", "Playlist name") }
    static var create: String { t("Oluştur", "Create") }
    static var cancel: String { t("Vazgeç", "Cancel") }
    static var removeFromThis: String { t("Bu listeden çıkar", "Remove from this playlist") }
    static var addToPlaylist: String { t("Çalma listesine ekle", "Add to playlist") }
    static var newListMenu: String { t("Yeni liste…", "New playlist…") }
    static var emptyPlaylist: String { t("Bu çalma listesi boş.\nŞarkı Ekle ile doldurmaya başla.", "This playlist is empty.\nTap Add Songs to fill it.") }
    static var addSongs: String { t("Şarkı Ekle", "Add Songs") }
    static var done: String { t("Bitti", "Done") }
    static var inPlaylist: String { t("Listede", "In playlist") }
    static var search: String { t("Ara", "Search") }
    static var sortTitle: String { t("Sırala", "Sort") }
    static var rename: String { t("Adını değiştir", "Rename") }
    static var save: String { t("Kaydet", "Save") }
    static var deletePlaylist: String { t("Çalma Listesini Sil", "Delete Playlist") }
    static var deleteWarning: String { t("Liste kalıcı olarak silinir. Şarkılar kitaplığında kalır.", "The playlist is deleted permanently. Its songs stay in your library.") }
    static var delete: String { t("Sil", "Delete") }
    static var removed: String { t("Listeden çıkarıldı", "Removed from playlist") }

    // Çalar
    static var play: String { t("Çal", "Play") }
    static var shuffle: String { t("Karıştır", "Shuffle") }
    static var playPause: String { t("Çal / Duraklat", "Play / Pause") }
    static var next: String { t("Sonraki", "Next") }
    static var previous: String { t("Önceki", "Previous") }
    static var `repeat`: String { t("Tekrarla", "Repeat") }
    static var options: String { t("Seçenekler", "Options") }

    // Ayarlar
    static var settings: String { t("Ayarlar", "Settings") }
    static var languageTitle: String { t("Dil", "Language") }
    static var account: String { t("Hesap", "Account") }
    static var user: String { t("Kullanıcı", "User") }
    static var server: String { t("Sunucu", "Server") }
    static var signOut: String { t("Çıkış Yap", "Sign Out") }
    static var about: String { t("Hakkında", "About") }
    static var version: String { t("Sürüm", "Version") }

    // İndirme
    static var downloads: String { t("İndirmeler", "Downloads") }
    static var download: String { t("İndir", "Download") }
    static var downloaded: String { t("İndirildi", "Downloaded") }
    static var remove: String { t("Kaldır", "Remove") }
    static var downloadQuality: String { t("İndirme kalitesi", "Download quality") }
    static var downloadHint: String { t("Düşük kalite telefonda daha az yer kaplar.", "Lower quality takes less space on your phone.") }
    static var noSpace: String { t("Telefonda yer kalmadı · Tekrar dene", "Not enough space · Try again") }
    static var removeDownloadTitle: String { t("İndirme kaldırılsın mı?", "Remove download?") }
    static var removeDownloadText: String { t("Şarkılar yalnızca telefondan silinir. Liste ve şarkılar kitaplığında kalır.", "Songs are only removed from this phone. They stay in your library.") }
    static var removeAllDownloads: String { t("Bütün indirmeleri kaldır", "Remove all downloads") }
    static var wifiOnly: String { t("Yalnızca Wi-Fi ile indir", "Download on Wi-Fi only") }
    static var usedSpace: String { t("Kullanılan alan", "Space used") }
    static var offlineBanner: String { t("Çevrimdışı · yalnızca indirilenler", "Offline · downloads only") }
    static var offlineEmpty: String { t("Çevrimdışısın ve burada inmiş şarkı yok.", "You're offline and nothing here is downloaded.") }

    // Şarkı yükleme
    static var library: String { t("Kitaplık", "Library") }
    static var uploadSong: String { t("Şarkı yükle", "Upload a song") }
    static var close: String { t("Kapat", "Close") }
    static var uploadHint: String { t("Telefonundaki bir ses dosyasını kitaplığına ekle. Sanatçı, albüm ve kapak internetten bulunur.", "Add an audio file from your phone to your library. Artist, album and cover are found online.") }
    static var chooseFile: String { t("Dosya seç", "Choose file") }
    static var findingInfo: String { t("Şarkının bilgileri aranıyor…", "Looking up song details…") }
    static var addingToLibrary: String { t("Kitaplığa ekleniyor… Bir iki dakika sürebilir, bu ekranı kapatabilirsin.", "Adding to your library… This can take a minute or two. You can close this screen.") }
    static var checkInfo: String { t("Emin olunamadı; bilgileri kontrol et ya da aşağıdan doğru şarkıyı seç.", "Not sure about this one. Check the details or pick the right song below.") }
    static var songTitle: String { t("Şarkı", "Title") }
    static var artistName: String { t("Sanatçı", "Artist") }
    static var albumName: String { t("Albüm", "Album") }
    static var choosePlaylist: String { t("Liste seç ve ekle", "Choose playlist and add") }
    static var whichPlaylist: String { t("Hangi listeye eklensin?", "Add to which playlist?") }
    static var noPlaylistJustLibrary: String { t("Listeye ekleme, yalnızca kitaplığa", "No playlist, library only") }
    static var foundOnline: String { t("İnternette bulunanlar", "Found online") }
    static var searchAgain: String { t("Yeniden ara", "Search again") }
    static var uploadAnother: String { t("Başka şarkı yükle", "Upload another") }
    static var uploadNotListed: String { t("Şarkı bilgisayara kaydedildi ama listeye eklenemedi. Kitaplıkta görününce elle ekleyebilirsin.", "The song was saved, but could not be added to the playlist. Add it by hand once it shows up.") }
    static var uploadHomeOnly: String { t("Şarkı yükleme şimdilik yalnızca ev ağında çalışıyor.", "Uploading only works on your home network for now.") }
    static var uploadUnreachable: String { t("Yükleme hizmetine ulaşılamadı. Bilgisayarda çalıştığından emin ol.", "Could not reach the upload service. Make sure it is running on the PC.") }
    static var uploadExpired: String { t("Yükleme zaman aşımına uğradı. Dosyayı yeniden seç.", "The upload expired. Choose the file again.") }
    static var fileTooBig: String { t("Dosya çok büyük.", "The file is too large.") }
    static var notAudio: String { t("Bu dosya bir ses dosyası değil.", "This is not an audio file.") }
    static var needsConnection: String { t("Bunun için bağlantı gerekiyor.", "This needs a connection.") }

    // Hatalar
    static var badAddress: String { t("Sunucu adresi geçersiz.", "The server address is not valid.") }
    static var sessionExpired: String { t("Oturum geçersiz. Yeniden giriş yap.", "Your session has expired. Sign in again.") }
    static var notAllowed: String { t("Bu işlem için yetkin yok.", "You don't have permission to do that.") }
    static var notFound: String { t("Bulunamadı.", "Not found.") }
    static var unreachable: String { t("Sunucuya ulaşılamadı. Adresi ve bağlantını kontrol et.", "Couldn't reach the server. Check the address and your connection.") }
    static var badResponse: String { t("Sunucudan beklenmeyen yanıt.", "Unexpected response from the server.") }
    static var wrongPassword: String { t("Kullanıcı adı ya da parola yanlış.", "Wrong username or password.") }
    static var unknownArtist: String { t("Bilinmeyen Sanatçı", "Unknown Artist") }

    // Parametreli metinler
    static func tab(_ tab: Tab) -> String {
        switch tab {
        case .playlists: return t("Listeler", "Playlists")
        case .albums: return t("Albümler", "Albums")
        case .songs: return t("Şarkılar", "Songs")
        case .genres: return t("Türler", "Genres")
        }
    }
    static func songs(_ count: Int) -> String { t("\(count) parça", count == 1 ? "1 song" : "\(count) songs") }
    static func genre(_ name: String) -> String { name == "Other" ? t("Diğer", "Other") : name }
    static func length(_ minutes: Int) -> String {
        let h = minutes / 60
        let m = minutes % 60
        return h > 0 ? t("\(h) sa \(m) dk", "\(h) hr \(m) min") : t("\(m) dk", "\(m) min")
    }
    static func sort(_ sort: Sort) -> String {
        switch sort {
        case .listOrder: return t("Liste sırası", "Playlist order")
        case .newest: return t("Son eklenen önce", "Recently added first")
        case .title: return t("Şarkı adı", "Title")
        case .artist: return t("Sanatçı", "Artist")
        case .album: return t("Albüm", "Album")
        case .duration: return t("Süre", "Duration")
        }
    }
    static func renamed(_ name: String) -> String { t("Yeni adı: “\(name)”", "Renamed to “\(name)”") }
    static func deleteQuestion(_ name: String) -> String { t("“\(name)” silinsin mi?", "Delete “\(name)”?") }
    static func created(_ name: String) -> String { t("“\(name)” oluşturuldu", "“\(name)” created") }
    static func alreadyIn(_ name: String) -> String { t("Zaten “\(name)” listesinde", "Already in “\(name)”") }
    static func addedTo(_ name: String) -> String { t("“\(name)” listesine eklendi", "Added to “\(name)”") }
    static func deleted(_ name: String) -> String { t("“\(name)” silindi", "“\(name)” deleted") }
    static func languageName(_ language: Language) -> String {
        switch language {
        case .system: return t("Telefonun dili", "Phone language")
        case .turkish: return "Türkçe"
        case .english: return "English"
        }
    }
    static func quality(_ quality: Quality) -> String {
        switch quality {
        case .low: return t("Düşük · 96 kbps", "Low · 96 kbps")
        case .normal: return t("Normal · 128 kbps", "Normal · 128 kbps")
        case .high: return t("Yüksek · 192 kbps", "High · 192 kbps")
        case .original: return t("Orijinal dosya", "Original file")
        }
    }
    static func downloading(_ done: Int, _ total: Int) -> String { t("İndiriliyor · \(done) / \(total)", "Downloading · \(done) / \(total)") }
    static func waitingWifi(_ done: Int, _ total: Int) -> String { t("Wi-Fi bekleniyor · \(done) / \(total)", "Waiting for Wi-Fi · \(done) / \(total)") }
    static func someFailed(_ count: Int) -> String { t("\(count) şarkı indirilemedi · Tekrar dene", "\(count) songs failed · Try again") }
    static func size(_ bytes: Int64) -> String {
        bytes >= 1_000_000_000
            ? String(format: "%.1f GB", locale: Locale.current, Double(bytes) / 1e9)
            : "\((bytes + 500_000) / 1_000_000) MB"
    }
    static func uploading(_ percent: Int) -> String { t("Yükleniyor · %\(percent)", "Uploading · \(percent)%") }
    static func uploadDone(_ title: String, _ list: String, _ existed: Bool) -> String {
        let noList = list.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if existed && noList { return t("“\(title)” zaten kitaplığında.", "“\(title)” is already in your library.") }
        if existed { return t("“\(title)” zaten kitaplığındaydı, “\(list)” listesine eklendi.", "“\(title)” was already in your library. It is now in “\(list)”.") }
        if noList { return t("“\(title)” kitaplığına eklendi.", "“\(title)” was added to your library.") }
        return t("“\(title)” kitaplığına ve “\(list)” listesine eklendi.", "“\(title)” was added to your library and to “\(list)”.")
    }
    static func serverError(_ code: Int) -> String { t("Sunucu hatası (\(code))", "Server error (\(code))") }
}
