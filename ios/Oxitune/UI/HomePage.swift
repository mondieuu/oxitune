import SwiftUI

struct SectionTitle: View {
    let text: String

    var body: some View {
        Text(text).font(.oxi(20, weight: .bold)).foregroundStyle(Palette.textPrimary)
            .accessibilityAddTraits(.isHeader)
            .padding(.bottom, 10)
    }
}

/// Ana sayfa: hazır listelere kısayollar, son çalınanlar, yeni albümler, favoriler ve çalma listeleri.
struct HomePage: View {
    @Environment(AppModel.self) private var vm
    let playlists: [Playlist]
    let open: (Playlist) -> Void

    static func symbol(_ list: Playlist) -> (icon: String, color: Color) {
        switch Smart(list) {
        case .favorites: return ("heart.fill", Palette.accent)
        case .mostPlayed: return ("chart.bar.fill", .orange)
        case .recentlyPlayed: return ("clock.fill", .blue)
        case .recentlyAdded: return ("sparkles", .purple)
        case nil: return ("music.note", Palette.accent)
        }
    }

    var body: some View {
        let smart = vm.smartLists
        VStack(alignment: .leading, spacing: 26) {
            if !smart.isEmpty {
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 12), GridItem(.flexible())], spacing: 12) {
                    ForEach(smart) { list in
                        let look = Self.symbol(list)
                        Button { open(list) } label: {
                            HStack(spacing: 10) {
                                Image(systemName: look.icon).font(.oxi(17, weight: .semibold)).foregroundStyle(.white)
                                    .frame(width: 38, height: 38)
                                    .background(look.color.gradient, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                                Text(S.title(list)).font(.oxi(15, weight: .semibold)).foregroundStyle(Palette.textPrimary)
                                    .lineLimit(2).minimumScaleFactor(0.85).multilineTextAlignment(.leading)
                                Spacer(minLength: 0)
                            }
                            .padding(9)
                            .background(Palette.elevated, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                        }
                        .buttonStyle(Bounce())
                    }
                }
            }
            shelf(S.recentAlbumsTitle, vm.recentAlbums)
            shelf(S.newAlbumsTitle, vm.newAlbums, all: .albums)
            shelf(S.favoriteCardsTitle, vm.favoriteCards)
            shelf(S.yourPlaylists, playlists, all: .playlists)
            if smart.isEmpty && vm.recentAlbums.isEmpty && vm.albums.isEmpty && vm.homeLoaded {
                VStack(spacing: 0) {
                    EmptyText(vm.homeError ?? (vm.offline.isOffline ? S.offlineEmpty : S.loading))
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
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// all verilirse başlığın sağında o sekmeye götüren "Tümü" durur.
    @ViewBuilder private func shelf(_ title: String, _ items: [Playlist], all: Tab? = nil) -> some View {
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text(title).font(.oxi(20, weight: .bold)).foregroundStyle(Palette.textPrimary).accessibilityAddTraits(.isHeader)
                    Spacer()
                    if let all {
                        Button(S.seeAll) { vm.tab = all }.font(.oxi(15)).foregroundStyle(Palette.accent)
                    }
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(alignment: .top, spacing: 14) {
                        ForEach(items) { item in
                            PlaylistCard(playlist: item, coverUrl: item.kind == .album ? vm.api.coverUrl(item.id) : vm.api.coverUrl(item)) { open(item) }
                                .frame(width: 140)
                                .contextMenu { FavoriteButton(list: item) }
                        }
                    }
                    .padding(.horizontal, 20)
                }
                .padding(.horizontal, -20)
                .padding(.bottom, -22) // kartların alt boşluğu raflar arasında iki kez sayılmasın
            }
        }
    }
}

/// Albüm ve sanatçı kartına basılı tutunca çıkan favori seçeneği.
struct FavoriteButton: View {
    @Environment(AppModel.self) private var vm
    let list: Playlist

    var body: some View {
        if vm.canFavorite(list) {
            let liked = vm.isFavorite(list)
            Button { vm.toggleFavorite(list) } label: { Label(liked ? S.unfavorite : S.favorite, systemImage: liked ? "heart.slash" : "heart") }
        }
    }
}

/// "Klasöre taşı" alt menüsü.
struct FolderMenu: View {
    @Environment(AppModel.self) private var vm
    let list: Playlist
    let onCreate: () -> Void

    var body: some View {
        let current = vm.folder(containing: list.id)
        Menu {
            ForEach(vm.folders.filter { $0.id != current?.id }) { folder in
                Button { vm.move(list, to: folder.id) } label: { Label(folder.name, systemImage: "folder") }
            }
            Button(action: onCreate) { Label(S.newFolder, systemImage: "folder.badge.plus") }
        } label: { Label(S.moveToFolder, systemImage: "folder") }
        if current != nil {
            Button { vm.move(list, to: nil) } label: { Label(S.removeFromFolder, systemImage: "folder.badge.minus") }
        }
    }
}

/// Klasörün içi.
struct FolderScreen: View {
    @Environment(AppModel.self) private var vm
    let bottomPad: CGFloat
    @State private var renaming = false
    @State private var deleting = false
    @State private var creating = false
    @State private var moving: Playlist?

    var body: some View {
        let folder = vm.folders.first { $0.id == vm.openId }
        let lists = folder.map(vm.content(of:)) ?? []
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    BackButton(title: vm.trail.last.map(S.title) ?? S.tab(vm.tab)) { vm.closePlaylist() }.offset(x: -4)
                    Spacer()
                    Menu {
                        Button { renaming = true } label: { Label(S.rename, systemImage: "pencil") }
                        Button(role: .destructive) { deleting = true } label: { Label(S.deleteFolder, systemImage: "trash") }
                    } label: {
                        Image(systemName: "ellipsis.circle").font(.oxi(21, weight: .medium)).foregroundStyle(Palette.accent)
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel(S.playlistOptions)
                }
                .frame(height: 44)
                .padding(.top, 6)
                Text(folder?.name ?? "").largeTitle().padding(.top, 6)
                Text(S.lists(lists.count)).font(.oxi(15)).foregroundStyle(Palette.textSecondary).padding(.bottom, 20)
                if lists.isEmpty {
                    EmptyText(S.folderEmpty)
                } else {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 148), spacing: 16, alignment: .top)], spacing: 0) {
                        ForEach(lists) { list in
                            PlaylistCard(playlist: list, coverUrl: vm.api.coverUrl(list)) { vm.openOnTop(list) }
                                .contextMenu {
                                    FolderMenu(list: list) {
                                        moving = list
                                        creating = true
                                    }
                                }
                        }
                    }
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, bottomPad)
        }
        .background(Palette.bg.ignoresSafeArea())
        .nameDialog(isPresented: $renaming, title: S.rename, confirm: S.save, hint: S.folderName, initial: folder?.name ?? "") { name in
            if let folder { vm.renameFolder(folder.id, name) }
        }
        .background(Color.clear.nameDialog(isPresented: $creating, title: S.newFolder, hint: S.folderName) { vm.createFolder($0, with: moving) })
        .alert(S.deleteFolder, isPresented: $deleting) {
            Button(S.cancel, role: .cancel) {}
            Button(S.delete, role: .destructive) { if let folder { vm.deleteFolder(folder.id) } }
        } message: {
            Text(S.deleteFolderText)
        }
    }
}
