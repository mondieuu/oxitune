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
    static var changeCover: String { t("Kapağı değiştir", "Change cover") }
    static var removeCover: String { t("Kapağı kaldır", "Remove cover") }
    static var coverChanged: String { t("Kapak değiştirildi", "Cover changed") }
    static var coverRemoved: String { t("Kapak kaldırıldı", "Cover removed") }
    static var coverFailed: String { t("Bu görsel kullanılamadı.", "This image couldn't be used.") }
    static var coverNotAllowed: String { t("Kapağı değiştirmek için sunucuda yönetici olman gerekiyor.", "You need to be a server administrator to change covers.") }
    static var playlistOptions: String { t("Liste seçenekleri", "Playlist options") }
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

    static var playNext: String { t("Sıradaki çal", "Play next") }
    static var addToQueue: String { t("Sıraya ekle", "Add to queue") }
    static var willPlayNext: String { t("Sıradaki olarak eklendi", "Will play next") }
    static var addedToQueue: String { t("Sıraya eklendi", "Added to queue") }
    static var upNext: String { t("Sırada", "Up Next") }
    static var queueEmpty: String { t("Sırada başka şarkı yok.", "Nothing else in the queue.") }
    static var edit: String { t("Düzenle", "Edit") }
    static var favorite: String { t("Favorilere ekle", "Add to favorites") }
    static var unfavorite: String { t("Favorilerden çıkar", "Remove from favorites") }
    static var favoriteAdded: String { t("Favorilere eklendi", "Added to favorites") }
    static var favoriteRemoved: String { t("Favorilerden çıkarıldı", "Removed from favorites") }
    static var downloadSong: String { t("Şarkıyı indir", "Download song") }
    static var removeSongDownload: String { t("İndirmeyi kaldır", "Remove download") }
    static var songDownloading: String { t("İndirilenlere eklendi", "Added to downloads") }
    static var songDownloadRemoved: String { t("İndirme kaldırıldı", "Download removed") }
    static var goToArtist: String { t("Sanatçıya git", "Go to artist") }
    static var lyrics: String { t("Şarkı sözleri", "Lyrics") }
    static var noLyrics: String { t("Bu şarkının sözleri sunucuda yok.", "The server has no lyrics for this song.") }
    static var sleepTimer: String { t("Uyku zamanlayıcısı", "Sleep timer") }
    static var sleepOff: String { t("Kapat", "Turn off") }
    static var sleepEnd: String { t("Şarkı bitince", "When this song ends") }
    static func sleepMinutes(_ m: Int) -> String { t("\(m) dakika", "\(m) minutes") }
    static func sleepSet(_ m: Int) -> String { t("Müzik \(m) dakika sonra duracak", "Music will stop in \(m) minutes") }
    static var sleepEndSet: String { t("Müzik bu şarkı bitince duracak", "Music will stop after this song") }
    static var sleepCleared: String { t("Uyku zamanlayıcısı kapatıldı", "Sleep timer turned off") }
    static var output: String { t("Ses çıkışı", "Audio output") }

    // Ayarlar
    static var appearance: String { t("Görünüm", "Appearance") }
    static func themeName(_ theme: Theme) -> String {
        switch theme {
        case .system: return t("Telefonun teması", "Phone setting")
        case .dark: return t("Koyu", "Dark")
        case .light: return t("Açık", "Light")
        }
    }
    static var playback: String { t("Çalma", "Playback") }
    static var streamQuality: String { t("Mobil veride akış kalitesi", "Streaming quality on cellular") }
    static var normalize: String { t("Ses dengeleme", "Volume normalization") }
    static var checkUpdates: String { t("Güncellemeleri denetle", "Check for updates") }
    static var checking: String { t("Denetleniyor…", "Checking…") }
    static var upToDate: String { t("Güncelsin", "You're up to date") }
    static func upToDateText(_ v: String) -> String { t("Oxitune \(v) en yeni sürüm.", "Oxitune \(v) is the latest version.") }
    static func updateAvailable(_ v: String) -> String { t("Yeni sürüm var: \(v)", "New version available: \(v)") }
    static var updateHow: String { t("iPhone'da uygulama kendini güncelleyemez. Mac'te güncel kodu indirip Xcode ile yeniden kur; verilerin kalır.", "On iPhone the app can't update itself. Get the latest code on a Mac and install it again with Xcode; your data stays.") }
    static var updateFailed: String { t("Sürüm bilgisi alınamadı.", "Couldn't check for updates.") }
    static var ok: String { t("Tamam", "OK") }
    static var openGitHub: String { t("GitHub'da aç", "Open on GitHub") }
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
    static var fetchSongs: String { t("Şarkı indir (Vinyra)", "Download songs (Vinyra)") }
    static var fetchHint: String { t("Her satıra bir şarkı adı yaz ya da YouTube / Spotify bağlantısı yapıştır. Çalma listesi bağlantıları da olur.", "Write one song per line, or paste a YouTube or Spotify link. Playlist links work too.") }
    static var fetchExample: String { t("tarkan kuzu kuzu\nbarış manço dağlar dağlar\nhttps://youtube.com/playlist?list=…", "queen bohemian rhapsody\ndaft punk get lucky\nhttps://youtube.com/playlist?list=…") }
    static var fetchList: String { t("Şarkı listesi", "Song list") }
    static var paste: String { t("Yapıştır", "Paste") }
    static var fetchAddTo: String { t("Eklenecek liste", "Add to playlist") }
    static var fetchStart: String { t("İndir", "Download") }
    static var fetchWhere: String { t("Şarkılar evdeki bilgisayara iner ve kitaplığına eklenir; telefona değil.", "Songs are downloaded by your home computer and added to your library, not to this phone.") }
    static var fetchPreparing: String { t("Hazırlanıyor…", "Preparing…") }
    static var fetchOpening: String { t("Çalma listesi açılıyor…", "Opening the playlist…") }
    static var fetchStop: String { t("Durdur", "Stop") }
    static var fetchStopping: String { t("Durduruluyor…", "Stopping…") }
    static var fetchAgain: String { t("Yeni liste", "New list") }
    static var fetchBackground: String { t("Bu ekranı ya da uygulamayı kapatabilirsin; indirme bilgisayarda sürer.", "You can close this screen or the app; the download continues on the computer.") }
    static var fetchNoTools: String { t("Bilgisayarda yt-dlp bulunamadı. Masaüstü Oxitune'da Şarkı indir'i bir kez açıp araçları kur.", "yt-dlp was not found on the computer. Open Download songs once in desktop Oxitune to install the tools.") }
    static var fetchOldService: String { t("Bilgisayardaki yükleme hizmeti şarkı indirmeyi bilmiyor; güncellenmesi gerekiyor.", "The upload service on the computer does not support downloading songs yet; it needs an update.") }
    static var fetchTooLong: String { t("Liste çok uzun. Daha kısa parçalar hâlinde gönder.", "The list is too long. Send it in smaller parts.") }
    static var fetchLost: String { t("İndirmenin durumu artık okunamıyor; hizmet yeniden başlamış olabilir.", "The download can no longer be followed; the service may have restarted.") }
    static func fetchLines(_ n: Int) -> String { t("\(n) satır", n == 1 ? "1 line" : "\(n) lines") }
    static func fetchProgress(_ done: Int, _ all: Int) -> String { t("\(done) / \(all) şarkı", "\(done) of \(all) songs") }
    static func fetchSummary(_ done: Int, _ failed: Int) -> String {
        failed == 0 ? t("\(done) şarkı kitaplığına eklendi", done == 1 ? "1 song added to your library" : "\(done) songs added to your library")
            : t("\(done) şarkı eklendi, \(failed) şarkı indirilemedi", "\(done) added, \(failed) failed")
    }
    static func fetchState(_ row: FetchRow) -> String {
        switch row.state {
        case .waiting: return t("Sırada", "Waiting")
        case .searching: return t("Aranıyor…", "Searching…")
        case .downloading: return t("İniyor · %\(row.percent)", "Downloading · \(row.percent)%")
        case .converting: return t("Dönüştürülüyor…", "Converting…")
        case .saving: return t("Bilgileri bulunuyor…", "Finding info…")
        case .adding: return t("Kitaplığa ekleniyor…", "Adding to the library…")
        case .done: return row.unlisted ? t("Kitaplığa eklendi; listeye eklenemedi", "Added to the library, but not to the playlist") : t("Eklendi", "Added")
        case .exists: return row.unlisted ? t("Kitaplıkta zaten vardı", "Already in the library") : t("Kitaplıkta zaten vardı", "Already in the library")
        case .failed: return row.error.isEmpty ? t("İndirilemedi", "Failed") : row.error
        case .cancelled: return t("Durduruldu", "Stopped")
        }
    }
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
        case .artists: return t("Sanatçılar", "Artists")
        case .songs: return t("Şarkılar", "Songs")
        case .genres: return t("Türler", "Genres")
        }
    }
    static func songs(_ count: Int) -> String { t("\(count) parça", count == 1 ? "1 song" : "\(count) songs") }
    static func genre(_ name: String) -> String { name == "Other" ? t("Diğer", "Other") : name }
    /// Listenin ekranda görünen adı: tür, hazır liste ve yerel listelerin adı dile göre çevrilir.
    static func title(_ playlist: Playlist) -> String {
        if playlist.id == Offline.singlesId { return t("İndirilen Şarkılar", "Downloaded Songs") }
        switch playlist.kind {
        case .genre: return genre(playlist.title)
        case .smart:
            switch Smart(playlist) {
            case .favorites: return t("Favoriler", "Favorites")
            case .mostPlayed: return t("En Çok Çalınan", "Most Played")
            case .recentlyPlayed: return t("Son Çalınan", "Recently Played")
            case .recentlyAdded: return t("Son Eklenen", "Recently Added")
            case nil: return playlist.title
            }
        default: return playlist.title
        }
    }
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
