import PhotosUI
import SwiftUI

// MARK: - Ana ekran "Müziğim"

struct HomeScreen: View {
    @Environment(AppModel.self) private var vm
    let bottomPad: CGFloat
    let onMore: (Track) -> Void
    @State private var creating = false
    @State private var creatingFolder = false
    @State private var folderFor: Playlist?
    @State private var newRule: RuleList?

    var body: some View {
        // Albüm ya da liste açılıp kapanınca her sekme kaldığı yerde dursun: her sekmenin kendi kaydırması var.
        ZStack {
            ForEach(Tab.allCases, id: \.self) { tab in
                let selected = tab == vm.tab
                HomeTab(tab: tab, selected: selected, bottomPad: bottomPad, onMore: onMore,
                        onCreate: { creating = true },
                        onCreateFolder: { list in
                            folderFor = list
                            creatingFolder = true
                        },
                        onCreateRule: { newRule = RuleList() })
                    .opacity(selected ? 1 : 0)
                    .allowsHitTesting(selected)
                    .accessibilityHidden(!selected)
            }
        }
        .background(Palette.bg.ignoresSafeArea())
        .nameDialog(isPresented: $creating) { vm.createPlaylist($0, nil) }
        .background(Color.clear.nameDialog(isPresented: $creatingFolder, title: S.newFolder, hint: S.folderName) { vm.createFolder($0, with: folderFor) })
        .sheet(item: $newRule) { RuleEditor(rule: $0, isNew: true) }
    }
}

private struct HomeTab: View {
    @Environment(AppModel.self) private var vm
    let tab: Tab
    let selected: Bool
    let bottomPad: CGFloat
    let onMore: (Track) -> Void
    let onCreate: () -> Void
    let onCreateFolder: (Playlist?) -> Void
    let onCreateRule: () -> Void
    @State private var deleting: Playlist?
    @State private var typing = false

    private let columns = [GridItem(.adaptive(minimum: 148), spacing: 16, alignment: .top)]

    var body: some View {
        let searching = selected && !vm.query.isBlank
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0, pinnedViews: .sectionHeaders) {
                    title.id("top")
                    Section {
                        if searching {
                            results
                        } else if typing && !vm.recentSearches.isEmpty {
                            recentSearches
                        } else {
                            ChipBar(selected: vm.tab) { vm.tab = $0 }.padding(.bottom, 18)
                            switch tab {
                            case .home: HomePage(playlists: vm.playlists, open: open)
                            case .albums: grid(vm.albums) { vm.api.coverUrl($0.id) }
                            case .artists: grid(vm.artists) { _ in nil }
                            case .genres: grid(vm.genres) { _ in nil }
                            case .songs: songs
                            case .playlists: playlists
                            }
                        }
                    } header: {
                        // Aşağı kaydırınca üstte asılı kalır.
                        SearchField(value: selected ? vm.query : "", hint: S.searchAllHint, onFocus: focusChanged, onSubmit: { vm.rememberSearch() }) {
                            vm.onQueryChange($0)
                        }
                            .padding(.top, 4)
                            .padding(.bottom, 14)
                            .background(Palette.bg.padding(.horizontal, -20))
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, bottomPad)
            }
            .onChange(of: searching) { _, now in
                // Listenin ortasında aramaya başlanınca sonuçlar baştan görünsün.
                if now { proxy.scrollTo("top", anchor: .top) }
            }
        }
        // Asılı arama çubuğunun üstünden, saatin arkasından liste görünmesin.
        .overlay(alignment: .top) { Color.clear.frame(height: 0).background(Palette.bg, ignoresSafeAreaEdges: .top) }
        .scrollDismissesKeyboard(.immediately)
        .refreshable { await vm.refreshNow() }
        .onChange(of: vm.openId) { _, id in
            // Arama klavyesi açık kalıp açılan listenin altını örtmesin.
            if id != nil { UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil) }
        }
        .alert(S.deleteQuestion(deleting?.title ?? ""), isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } })) {
            Button(S.cancel, role: .cancel) {}
            Button(S.delete, role: .destructive) {
                if let deleting { vm.deletePlaylist(deleting) }
            }
        } message: {
            Text(S.deleteWarning)
        }
    }

    private func focusChanged(_ now: Bool) {
        if now {
            typing = true
        } else {
            // Son aramalardan birine dokunuluyorsa liste dokunuş bitmeden kaybolmasın.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { typing = false }
        }
    }

    private func open(_ list: Playlist) {
        if !vm.query.isBlank { vm.rememberSearch() }
        vm.openPlaylist(list)
    }

    private var recentSearches: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(S.recentSearches).font(.oxi(20, weight: .bold)).foregroundStyle(Palette.textPrimary).accessibilityAddTraits(.isHeader)
                Spacer()
                Button(S.clear) { vm.clearRecentSearches() }.font(.oxi(15)).foregroundStyle(Palette.accent)
            }
            .padding(.bottom, 6)
            ForEach(vm.recentSearches, id: \.self) { text in
                Button { vm.onQueryChange(text) } label: {
                    HStack(spacing: 12) {
                        Image(systemName: "clock.arrow.circlepath").foregroundStyle(Palette.textSecondary)
                        Text(text).foregroundStyle(Palette.textPrimary).lineLimit(1)
                        Spacer()
                    }
                    .font(.oxi(17))
                    .padding(.vertical, 12)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                Hairline()
            }
        }
    }

    private var title: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .bottom) {
                Text(S.myMusic).largeTitle()
                Spacer()
                Button { vm.settingsOpen = true } label: {
                    Image(systemName: "gearshape.fill")
                        .font(.oxi(17))
                        .foregroundStyle(Palette.accent)
                        .frame(width: 34, height: 34)
                        .background(Palette.elevated2, in: Circle())
                }
                .buttonStyle(Bounce(scale: 0.9))
                .accessibilityLabel(S.settings)
                .padding(.bottom, 4)
            }
            .padding(.top, 36)
            .padding(.bottom, 6)
            if vm.offline.isOffline {
                Text(S.offlineBanner).font(.oxi(13, weight: .medium)).foregroundStyle(Palette.accent).padding(.bottom, 6)
            }
        }
    }

    private func subtitle(_ track: Track) -> String {
        [track.artist, track.album].filter { !$0.isBlank }.joined(separator: " · ")
    }

    private func rows(_ list: [Track]) -> some View {
        ForEach(Array(list.enumerated()), id: \.element.id) { i, track in
            TrackRow(
                index: i,
                track: track,
                subtitle: subtitle(track),
                playing: vm.currentId == track.id,
                animate: vm.isPlaying,
                showDivider: i > 0,
                coverUrl: .some(vm.api.coverUrl(track.imageId, size: 160)),
                downloaded: vm.offline.done.contains(track.id),
                onMore: vm.offline.isOffline ? nil : { onMore(track) },
                onClick: {
                    if !vm.query.isBlank { vm.rememberSearch() }
                    vm.play(list, i)
                }
            )
            .trackSwipe(liked: vm.isFavorite(track), onQueue: { vm.addToQueue(track) }, onFavorite: { vm.toggleFavorite(track) })
        }
    }

    @ViewBuilder private var results: some View {
        let lists = vm.foundLists
        ForEach(lists) { list in
            Button { open(list) } label: {
                HStack(spacing: 12) {
                    Artwork(url: list.kind == .album ? vm.api.coverUrl(list.id, size: 160) : list.kind == .playlist ? vm.api.coverUrl(list, size: 160) : list.covers.first.flatMap { vm.api.coverUrl($0, size: 160) },
                            seed: list.title, corner: list.kind == .artist ? 24 : 6,
                            symbol: list.kind == .artist ? "person.fill" : "music.note")
                        .frame(width: 48, height: 48)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(S.title(list)).font(.oxi(17)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                        Text(list.kind == .album && !list.artist.isBlank ? "\(S.kindName(list.kind)) · \(list.artist)" : S.kindName(list.kind))
                            .font(.oxi(13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right").font(.oxi(13, weight: .semibold)).foregroundStyle(Palette.textSecondary.opacity(0.6))
                }
                .padding(.vertical, 7)
                .contentShape(Rectangle())
            }
            .buttonStyle(Bounce(scale: 0.98))
            .accessibilityElement(children: .combine)
        }
        if !lists.isEmpty && !vm.results.isEmpty {
            Text(S.songsHeader).font(.oxi(13, weight: .semibold)).foregroundStyle(Palette.textSecondary)
                .padding(.top, 14).padding(.bottom, 2)
        }
        rows(vm.results)
        if vm.results.isEmpty && lists.isEmpty { EmptyText(S.noResults) }
    }

    @ViewBuilder private var songs: some View {
        let enabled = !vm.songs.isEmpty
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 14) {
                TintedButton(text: S.play, icon: "play.fill", enabled: enabled) { vm.play(vm.songs, 0, shuffleOn: false) }
                TintedButton(text: S.shuffle, icon: "shuffle", enabled: enabled) {
                    vm.play(vm.songs, Int.random(in: 0..<vm.songs.count), shuffleOn: true)
                }
            }
            Spacer().frame(height: 12)
            Text(S.songs(vm.songs.count)).font(.oxi(13)).foregroundStyle(Palette.textSecondary)
        }
        .padding(.bottom, 10)
        rows(vm.songs)
    }

    @ViewBuilder private func grid(_ items: [Playlist], cover: @escaping (Playlist) -> URL?) -> some View {
        LazyVGrid(columns: columns, spacing: 0) {
            ForEach(items) { item in
                PlaylistCard(playlist: item, coverUrl: cover(item)) { vm.openPlaylist(item) }
                    .contextMenu { FavoriteButton(list: item) }
            }
        }
        if items.isEmpty && vm.homeLoaded {
            EmptyText(vm.homeError ?? (vm.offline.isOffline ? S.offlineEmpty : S.loading))
        }
    }

    @ViewBuilder private var playlists: some View {
        let inFolder = Set(vm.folders.flatMap(\.lists))
        let loose = vm.playlists.filter { !inFolder.contains($0.id) }
        let rules = vm.ruleLists.filter { !inFolder.contains($0.id) && (!vm.offline.isOffline || $0.trackCount > 0) }
        if !vm.offline.isOffline {
            Menu {
                Button(action: onCreate) { Label(S.newList, systemImage: "music.note.list") }
                Button(action: onCreateRule) { Label(S.newSmartList, systemImage: "wand.and.stars") }
                Button { onCreateFolder(nil) } label: { Label(S.newFolder, systemImage: "folder.badge.plus") }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "plus").font(.oxi(17, weight: .semibold))
                    Text(S.create).font(.oxi(17, weight: .semibold))
                }
                .foregroundStyle(Palette.accent)
                .frame(maxWidth: .infinity)
                .frame(height: 48)
                .background(Palette.fill, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            }
            .padding(.bottom, 22)
        }
        if !vm.folders.isEmpty {
            SectionTitle(text: S.folders)
            VStack(spacing: 0) {
                ForEach(Array(vm.folderCards.enumerated()), id: \.element.id) { i, folder in
                    if i > 0 { Hairline().padding(.leading, 54) }
                    Button { vm.openPlaylist(folder) } label: {
                        HStack(spacing: 14) {
                            Image(systemName: "folder.fill").font(.oxi(22)).foregroundStyle(Palette.accent).frame(width: 40)
                            Text(folder.title).font(.oxi(17)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                            Spacer()
                            Text(S.lists(folder.trackCount)).font(.oxi(14)).foregroundStyle(Palette.textSecondary)
                            Image(systemName: "chevron.right").font(.oxi(13, weight: .semibold)).foregroundStyle(Palette.textTertiary)
                        }
                        .padding(.vertical, 12)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.bottom, 22)
        }
        if !rules.isEmpty {
            SectionTitle(text: S.smartLists)
            LazyVGrid(columns: columns, spacing: 0) {
                ForEach(rules) { list in
                    PlaylistCard(playlist: list, coverUrl: nil) { vm.openPlaylist(list) }
                        .contextMenu { FolderMenu(list: list) { onCreateFolder(list) } }
                }
            }
        }
        if !vm.folders.isEmpty || !rules.isEmpty, !loose.isEmpty { SectionTitle(text: S.yourPlaylists) }
        LazyVGrid(columns: columns, spacing: 0) {
            ForEach(loose) { playlist in
                PlaylistCard(playlist: playlist, coverUrl: vm.api.coverUrl(playlist)) { vm.openPlaylist(playlist) }
                    .contextMenu {
                        if playlist.id != Offline.singlesId {
                            FolderMenu(list: playlist) { onCreateFolder(playlist) }
                            if !vm.offline.isOffline {
                                Button(role: .destructive) { deleting = playlist } label: { Label(S.deletePlaylist, systemImage: "trash") }
                            }
                        }
                    }
            }
            // Tek tek indirilen şarkılar (çevrimdışıyken zaten listelerin arasında gelir)
            if !vm.offline.isOffline, let singles = vm.offline.saved(Offline.singlesId) {
                PlaylistCard(playlist: singles.list, coverUrl: nil, symbol: "arrow.down.circle.fill") { vm.openPlaylist(singles.list) }
            }
        }
        if vm.playlists.isEmpty && vm.homeLoaded && (vm.homeError != nil || (vm.offline.isOffline && rules.isEmpty)) {
            VStack(spacing: 0) {
                EmptyText(vm.homeError ?? (vm.offline.isOffline ? S.offlineEmpty : S.noPlaylists))
                if vm.homeError != nil {
                    Button { vm.loadHome() } label: {
                        Text(S.retry).font(.oxi(17, weight: .semibold)).foregroundStyle(Palette.accent).padding(12)
                    }
                    .buttonStyle(Bounce())
                }
            }
            .frame(maxWidth: .infinity)
        }
    }
}

struct PlaylistCard: View {
    @Environment(AppModel.self) private var vm
    let playlist: Playlist
    let coverUrl: URL?
    var symbol = "music.note"
    var showYear = false
    let onClick: () -> Void

    private var subtitle: String {
        if showYear && playlist.year > 0 { return String(playlist.year) }
        return playlist.artist.ifBlank(S.songs(playlist.trackCount))
    }

    var body: some View {
        Button(action: onClick) {
            VStack(alignment: .leading, spacing: 0) {
                if playlist.isLocal {
                    GenreArtwork(urls: playlist.covers.map { vm.api.coverUrl($0, size: 300) }, seed: playlist.title)
                } else {
                    Artwork(url: coverUrl, seed: playlist.title, symbol: symbol)
                }
                Spacer().frame(height: 8)
                Text(S.title(playlist))
                    .font(.oxi(15, weight: .medium))
                    .foregroundStyle(Palette.textPrimary)
                    .lineLimit(1)
                Text(subtitle)
                    .font(.oxi(13))
                    .foregroundStyle(Palette.textSecondary)
                    .lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.bottom, 22)
            .contentShape(Rectangle())
        }
        .buttonStyle(Bounce())
    }
}

// MARK: - Çalma listesinin içi

struct DetailScreen: View {
    @Environment(AppModel.self) private var vm
    let bottomPad: CGFloat
    let onMore: (Track) -> Void
    @State private var confirmDelete = false
    @State private var searching = false
    @State private var query = ""
    @State private var sorting = false
    @State private var renaming = false
    @State private var pickingCover = false
    @State private var reordering = false
    @State private var editing: RuleList?
    @State private var deletingRule = false
    @State private var creatingFolder = false
    @State private var pickedCover: PhotosPickerItem?

    private var optionsIcon: some View {
        Image(systemName: "ellipsis.circle").font(.oxi(21, weight: .medium)).foregroundStyle(Palette.accent)
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
    }

    private func stopSearch() {
        searching = false
        query = ""
    }

    var body: some View {
        let header = vm.header
        let tracks = vm.tracks
        let isPlaylist = header?.kind == .playlist && header?.id != Offline.singlesId
        // Ekranda görünen ve çalınan: sıralanmış, aramayla süzülmüş parçalar
        let shown = tracks?.sortedFor(vm.sort).filter { $0.matches(query) }

        ScrollView {
            LazyVStack(spacing: 0) {
                HStack(spacing: 0) {
                    BackButton(title: vm.trail.last.map(S.title) ?? S.tab(vm.tab)) { vm.closePlaylist() }.offset(x: -4)
                    Spacer()
                    if let header, let tracks { DownloadButton(list: header, tracks: tracks) }
                    if header?.kind != .album, tracks?.isEmpty == false {
                        NavIcon(icon: "magnifyingglass", label: S.search) {
                            if searching { stopSearch() } else { searching = true }
                        }
                        NavIcon(icon: "arrow.up.arrow.down", label: S.sortTitle) { sorting = true }
                    }
                    if let header, vm.canFavorite(header) {
                        let liked = vm.isFavorite(header)
                        NavIcon(icon: liked ? "heart.fill" : "heart", label: liked ? S.unfavorite : S.favorite) { vm.toggleFavorite(header) }
                    }
                    if let header, header.kind == .rule {
                        Menu {
                            Button {
                                if var rule = vm.rules.first(where: { $0.id == header.id }) {
                                    if rule.rules.isEmpty { rule.rules = [.init()] }
                                    editing = rule
                                }
                            } label: { Label(S.editRules, systemImage: "slider.horizontal.3") }
                            FolderMenu(list: header) { creatingFolder = true }
                            Button(role: .destructive) { deletingRule = true } label: { Label(S.deleteSmartList, systemImage: "trash") }
                        } label: { optionsIcon }
                            .accessibilityLabel(S.playlistOptions)
                    }
                    if let header, isPlaylist, !vm.offline.isOffline {
                        Menu {
                            Button { renaming = true } label: { Label(S.rename, systemImage: "pencil") }
                            if (tracks?.count ?? 0) > 1 {
                                Button { reordering = true } label: { Label(S.reorder, systemImage: "line.3.horizontal") }
                            }
                            Button { pickingCover = true } label: { Label(S.changeCover, systemImage: "photo") }
                            if !header.imageTag.isBlank {
                                Button { vm.removeCover(header) } label: { Label(S.removeCover, systemImage: "photo.badge.minus") }
                            }
                            FolderMenu(list: header) { creatingFolder = true }
                            Button(role: .destructive) { confirmDelete = true } label: { Label(S.deletePlaylist, systemImage: "trash") }
                        } label: { optionsIcon }
                            .accessibilityLabel(S.playlistOptions)
                    }
                }
                .frame(height: 44)
                .padding(.top, 6)

                if searching {
                    SearchField(value: query, autoFocus: true) { query = $0 }.padding(.top, 6).padding(.bottom, 8)
                }

                // Aramada kapak gizlenir; sonuçlar klavyenin üstünde kalsın.
                if let header, !searching {
                    hero(header, tracks: tracks, shown: shown, isPlaylist: isPlaylist)
                    if header.kind == .artist { albumShelf }
                }

                if let tracks, let shown {
                    if tracks.isEmpty {
                        EmptyText(vm.offline.isOffline ? S.offlineEmpty : S.emptyPlaylist)
                        if isPlaylist && !vm.offline.isOffline {
                            TintedButton(text: S.addSongs, icon: "plus") { vm.adderOpen = true }
                        }
                    } else if shown.isEmpty {
                        EmptyText(S.noResults)
                    } else {
                        ForEach(Array(shown.enumerated()), id: \.offset) { i, track in
                            TrackRow(
                                index: i,
                                track: track,
                                subtitle: track.artist,
                                playing: vm.currentId == track.id,
                                animate: vm.isPlaying,
                                showDivider: i > 0,
                                coverUrl: header?.kind != .album ? .some(vm.api.coverUrl(track.imageId, size: 160)) : nil,
                                downloaded: vm.offline.done.contains(track.id),
                                onMore: vm.offline.isOffline ? nil : { onMore(track) },
                                onClick: { vm.play(shown, i) }
                            )
                            .trackSwipe(liked: vm.isFavorite(track), onQueue: { vm.addToQueue(track) }, onFavorite: { vm.toggleFavorite(track) })
                        }
                    }
                } else {
                    ProgressView().tint(Palette.textSecondary).padding(.top, 24)
                }

                if isPlaylist && tracks != nil && !searching && !vm.offline.isOffline {
                    Button { confirmDelete = true } label: {
                        Text(S.deletePlaylist).font(.oxi(15)).foregroundStyle(Palette.accent)
                            .frame(maxWidth: .infinity)
                            .padding(14)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .padding(.top, 24)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, bottomPad)
        }
        .scrollDismissesKeyboard(.immediately)
        .background(Palette.bg.ignoresSafeArea())
        .sheet(isPresented: $sorting) {
            SortSheet(selected: vm.sort) { sort in
                vm.chooseSort(sort)
                sorting = false
            }
        }
        .sheet(isPresented: $reordering) {
            if let header { ReorderSheet(list: header) }
        }
        .sheet(item: $editing) { RuleEditor(rule: $0, isNew: false) }
        .background(Color.clear.nameDialog(isPresented: $creatingFolder, title: S.newFolder, hint: S.folderName) { vm.createFolder($0, with: vm.header) })
        .background(Color.clear.alert(S.deleteQuestion(header?.title ?? ""), isPresented: $deletingRule) {
            Button(S.cancel, role: .cancel) {}
            Button(S.delete, role: .destructive) { if let id = vm.header?.id { vm.deleteRule(id) } }
        } message: { Text(S.deleteSmartText) })
        .photosPicker(isPresented: $pickingCover, selection: $pickedCover, matching: .images)
        .onChange(of: pickedCover) { _, item in
            guard let item, let header = vm.header else { return }
            pickedCover = nil
            Task {
                if let data = try? await item.loadTransferable(type: Data.self), let image = UIImage(data: data) {
                    vm.setCover(header, image)
                } else {
                    vm.toast(S.coverFailed)
                }
            }
        }
        .nameDialog(isPresented: $renaming, title: S.rename, confirm: S.save, initial: header?.title ?? "") { name in
            if let header = vm.header { vm.renamePlaylist(header, name) }
        }
        .alert(S.deleteQuestion(header?.title ?? ""), isPresented: $confirmDelete) {
            Button(S.cancel, role: .cancel) {}
            Button(S.delete, role: .destructive) {
                if let header = vm.header { vm.deletePlaylist(header) }
            }
        } message: {
            Text(S.deleteWarning)
        }
    }

    /// Sanatçının albümleri; yana kaydırılır.
    @ViewBuilder private var albumShelf: some View {
        let albums = vm.artistAlbums
        if !albums.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                Text(S.albumsHeader).font(.oxi(20, weight: .bold)).foregroundStyle(Palette.textPrimary)
                    .accessibilityAddTraits(.isHeader)
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(alignment: .top, spacing: 14) {
                        ForEach(albums) { album in
                            PlaylistCard(playlist: album, coverUrl: vm.api.coverUrl(album.id), showYear: true) { vm.openOnTop(album) }
                                .frame(width: 140)
                        }
                    }
                    .padding(.horizontal, 20)
                }
                .padding(.horizontal, -20)
                Text(S.songsHeader).font(.oxi(20, weight: .bold)).foregroundStyle(Palette.textPrimary)
                    .accessibilityAddTraits(.isHeader)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.bottom, 8)
        }
    }

    @ViewBuilder
    private func hero(_ header: Playlist, tracks: [Track]?, shown: [Track]?, isPlaylist: Bool) -> some View {
        VStack(spacing: 0) {
            Group {
                if header.isLocal {
                    GenreArtwork(urls: header.covers.map { vm.api.coverUrl($0, size: 300) }, seed: header.title, corner: 12)
                } else if header.kind == .smart || header.id == Offline.singlesId {
                    Artwork(url: nil, seed: header.title, corner: 12)
                } else {
                    Artwork(url: vm.api.coverUrl(header), seed: header.title, corner: 12)
                }
            }
            .containerRelativeFrame(.horizontal) { width, _ in min(260, (width - 40) * 0.62) }
            Spacer().frame(height: 18)
            let canRename = isPlaylist && !vm.offline.isOffline
            Button { renaming = true } label: {
                HStack(spacing: 0) {
                    // Kalem kadar boşluk solda da dursun ki ad ortada kalsın.
                    if canRename { Spacer().frame(width: 26) }
                    Text(S.title(header))
                        .font(.oxi(22, weight: .bold))
                        .foregroundStyle(Palette.textPrimary)
                        .multilineTextAlignment(.center)
                    if canRename {
                        Spacer().frame(width: 8)
                        Image(systemName: "pencil").font(.oxi(16, weight: .semibold)).foregroundStyle(Palette.accent)
                            .frame(width: 18)
                            .accessibilityLabel(S.rename)
                    }
                }
            }
            .buttonStyle(Bounce())
            .disabled(!canRename)
            if !header.artist.isBlank {
                Text(header.artist).font(.oxi(17)).foregroundStyle(Palette.accent).multilineTextAlignment(.center)
            }
            Spacer().frame(height: 2)
            let count = tracks?.count ?? header.trackCount
            let minutes = Int((header.duration / 60).rounded())
            Text((header.year > 0 ? "\(String(header.year)) · " : "") + "\(S.songs(count)) · \(S.length(minutes))").font(.oxi(15)).foregroundStyle(Palette.textSecondary)
            DownloadStatus(listId: header.id)
            Spacer().frame(height: 18)
            let enabled = shown?.isEmpty == false
            HStack(spacing: 14) {
                TintedButton(text: S.play, icon: "play.fill", enabled: enabled) {
                    if let shown { vm.play(shown, 0, shuffleOn: false) }
                }
                TintedButton(text: S.shuffle, icon: "shuffle", enabled: enabled) {
                    if let shown, !shown.isEmpty { vm.play(shown, Int.random(in: 0..<shown.count), shuffleOn: true) }
                }
            }
            .frame(maxWidth: 420)
            if isPlaylist && tracks?.isEmpty == false && !vm.offline.isOffline {
                Spacer().frame(height: 12)
                TintedButton(text: S.addSongs, icon: "plus") { vm.adderOpen = true }.frame(maxWidth: 420)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 8)
        .padding(.bottom, 22)
    }
}

private struct SortSheet: View {
    let selected: Sort
    let onSelect: (Sort) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text(S.sortTitle).font(.oxi(17, weight: .semibold)).foregroundStyle(Palette.textPrimary)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 8)
                ForEach(Sort.allCases, id: \.self) { sort in
                    Button { onSelect(sort) } label: {
                        HStack {
                            Text(S.sort(sort)).font(.oxi(17)).foregroundStyle(sort == selected ? Palette.accent : Palette.textPrimary)
                            Spacer()
                            if sort == selected {
                                Image(systemName: "checkmark").font(.oxi(17, weight: .semibold)).foregroundStyle(Palette.accent)
                            }
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 14)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.top, 24)
            .padding(.bottom, 24)
        }
        .oxituneSheet()
    }
}

/// Çalma listesinin sırasını sürükleyerek değiştirme. Sunucudaki sıra gösterilir; seçili sıralama burada uygulanmaz.
private struct ReorderSheet: View {
    @Environment(AppModel.self) private var vm
    @Environment(\.dismiss) private var dismiss
    let list: Playlist

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(vm.tracks ?? [], id: \.entryId) { track in
                        HStack(spacing: 12) {
                            Artwork(url: vm.api.coverUrl(track.imageId, size: 120), seed: track.album, corner: 5).frame(width: 40, height: 40)
                                .accessibilityHidden(true)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(track.title).font(.oxi(16)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                                Text(track.artist).font(.oxi(13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                            }
                        }
                        .listRowBackground(Palette.fill)
                    }
                    .onMove { vm.moveInPlaylist(list, from: $0, to: $1) }
                } footer: {
                    Text(S.reorderHint)
                }
            }
            .environment(\.editMode, .constant(.active))
            .scrollContentBackground(.hidden)
            .background(Palette.elevated)
            .navigationTitle(S.reorder)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(S.done) { dismiss() }.tint(Palette.accent)
                }
            }
        }
        .presentationDetents([.large])
        .onChange(of: vm.offline.isOffline) { _, off in if off { dismiss() } }
        .onAppear {
            // Sürüklenen sıra sunucudaki sıradır; ekrandaki liste de onu göstersin.
            if vm.sort != .listOrder { vm.chooseSort(.listOrder) }
        }
    }
}
