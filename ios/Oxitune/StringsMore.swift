import Foundation

/// 4.0 ile gelen ekranların yazıları.
extension S {
    // Ana sayfa
    static var recentAlbumsTitle: String { t("Son çalınanlar", "Recently Played") }
    static var newAlbumsTitle: String { t("Son eklenen albümler", "Recently Added Albums") }
    static var favoriteCardsTitle: String { t("Favori albüm ve sanatçılar", "Favorite Albums & Artists") }
    static var yourPlaylists: String { t("Çalma listelerin", "Your Playlists") }
    static var seeAll: String { t("Tümü", "See All") }
    static var recentSearches: String { t("Son aramalar", "Recent Searches") }
    static var clearSearches: String { t("Son aramaları temizle", "Clear recent searches") }

    // Akıllı listeler
    static var smartList: String { t("Akıllı liste", "Smart playlist") }
    static var smartLists: String { t("Akıllı listeler", "Smart Playlists") }
    static var newSmartList: String { t("Yeni akıllı liste", "New smart playlist") }
    static var editRules: String { t("Kuralları düzenle", "Edit rules") }
    static var deleteSmartList: String { t("Akıllı listeyi sil", "Delete smart playlist") }
    static var deleteSmartText: String { t("Yalnızca kural silinir; şarkılar kitaplıkta kalır.", "Only the rules are deleted; your songs stay in the library.") }
    static var ruleName: String { t("Liste adı", "Playlist name") }
    static var rulesTitle: String { t("Kurallar", "Rules") }
    static var addRule: String { t("Kural ekle", "Add rule") }
    static var matchAll: String { t("Tümüne uyanlar", "Match all") }
    static var matchAny: String { t("Herhangi birine uyanlar", "Match any") }
    static var orderTitle: String { t("Sıralama", "Order") }
    static var limitTitle: String { t("En fazla", "Limit") }
    static var noLimit: String { t("Sınırsız", "No limit") }
    static var chooseGenre: String { t("Tür seç", "Choose genre") }
    static var textHint: String { t("Aranacak yazı", "Text to match") }
    static var ruleFooter: String { t("Akıllı listeler bu telefonda durur ve kitaplık değiştikçe kendiliğinden güncellenir. Jellyfin'in diğer uygulamalarında görünmez.", "Smart playlists live on this phone and update as your library changes. Other Jellyfin apps don't show them.") }
    static func matching(_ n: Int) -> String { t("\(n) şarkı uyuyor", n == 1 ? "1 song matches" : "\(n) songs match") }
    static func field(_ field: RuleList.Field) -> String {
        switch field {
        case .artist: return t("Sanatçıda geçen", "Artist contains")
        case .album: return t("Albümde geçen", "Album contains")
        case .title: return t("Şarkı adında geçen", "Title contains")
        case .genre: return t("Tür", "Genre is")
        case .yearFrom: return t("Bu yıldan yeni", "Year from")
        case .yearTo: return t("Bu yıldan eski", "Year up to")
        case .favorite: return t("Favorilerde olan", "Is a favorite")
        case .notFavorite: return t("Favorilerde olmayan", "Is not a favorite")
        case .playedAtLeast: return t("En az şu kadar çalınan", "Played at least")
        case .neverPlayed: return t("Hiç çalınmayan", "Never played")
        case .addedWithin: return t("Son günlerde eklenen", "Added in the last")
        case .longerThan: return t("Şundan uzun", "Longer than")
        case .shorterThan: return t("Şundan kısa", "Shorter than")
        }
    }
    static func unit(_ field: RuleList.Field, _ n: Int) -> String {
        switch field {
        case .playedAtLeast: return t("\(n) kez", n == 1 ? "1 time" : "\(n) times")
        case .addedWithin: return t("\(n) gün", n == 1 ? "1 day" : "\(n) days")
        case .longerThan, .shorterThan: return t("\(n) dakika", n == 1 ? "1 minute" : "\(n) minutes")
        default: return String(n)
        }
    }
    static func order(_ order: RuleList.Order) -> String {
        switch order {
        case .title: return t("Ada göre", "Title")
        case .artist: return t("Sanatçıya göre", "Artist")
        case .newest: return t("Son eklenen önce", "Newest first")
        case .mostPlayed: return t("En çok çalınan önce", "Most played first")
        case .recentlyPlayed: return t("Son çalınan önce", "Recently played first")
        }
    }

    // Klasörler
    static var folder: String { t("Klasör", "Folder") }
    static var folders: String { t("Klasörler", "Folders") }
    static var newFolder: String { t("Yeni klasör", "New folder") }
    static var folderName: String { t("Klasör adı", "Folder name") }
    static var moveToFolder: String { t("Klasöre taşı", "Move to folder") }
    static var removeFromFolder: String { t("Klasörden çıkar", "Remove from folder") }
    static var deleteFolder: String { t("Klasörü sil", "Delete folder") }
    static var deleteFolderText: String { t("İçindeki listeler silinmez, klasörün dışına çıkar.", "The playlists inside aren't deleted; they move out of the folder.") }
    static var folderEmpty: String { t("Bu klasör boş. Bir listeye basılı tutup “Klasöre taşı”yı seç.", "This folder is empty. Touch and hold a playlist and choose “Move to folder”.") }
    static func lists(_ n: Int) -> String { t("\(n) liste", n == 1 ? "1 playlist" : "\(n) playlists") }

    // Küçük işler
    static var goToAlbum: String { t("Albüme git", "Go to album") }
    static var shareSong: String { t("Şarkıyı paylaş", "Share song") }
    static var shareLyrics: String { t("Sözleri paylaş", "Share lyrics") }
    static var pickLines: String { t("Paylaşılacak satırları seç (en çok 6)", "Choose lines to share (up to 6)") }
    static var share: String { t("Paylaş", "Share") }
    static var queueShort: String { t("Sıraya", "Queue") }
    static var favoriteShort: String { t("Favori", "Favorite") }
    static var volume: String { t("Ses düzeyi", "Volume") }

    // Ayarlar
    static var haptics: String { t("Dokunuşta titreşim", "Haptic feedback") }
    static var themeTitle: String { t("Tema", "Theme") }
    static var cellularShort: String { t("Mobil veride kalite", "Cellular quality") }
    static var downloadShort: String { t("İndirme kalitesi", "Download quality") }
    static var signOutQuestion: String { t("Çıkış yapılsın mı?", "Sign out?") }
    static var signOutText: String { t("İndirilen şarkılar telefonda kalır. Yeniden girmek için parolan gerekir.", "Downloaded songs stay on the phone. You'll need your password to sign in again.") }
    static var searchTitle: String { t("Arama", "Search") }
}
