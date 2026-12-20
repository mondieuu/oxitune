import SwiftUI

/// Açık çalma listesine şarkı ekleme: bütün şarkılar, türler ya da başka bir liste içinden + ile.
struct AddSongsScreen: View {
    @Environment(AppModel.self) private var vm
    @State private var tab = Tab.songs
    @State private var picked: Playlist? // içine girilen tür ya da liste
    @State private var pickedTracks: [Track]?
    @State private var query = ""

    private func shownTitle(_ playlist: Playlist) -> String {
        playlist.kind == .genre ? S.genre(playlist.title) : playlist.title
    }

    private func leave() {
        picked = nil
        query = ""
    }

    var body: some View {
        // nil: şarkı yerine tür/liste adları gösteriliyor ya da parçalar yükleniyor
        let source = picked != nil ? pickedTracks : vm.songs
        let songs = source?.filter { $0.matches(query) }
        let showingSongs = tab == .songs || picked != nil
        let inList = Set((vm.tracks ?? []).map(\.id))

        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(S.addSongs).font(.system(size: 20, weight: .bold)).foregroundStyle(Palette.textPrimary)
                        Text(vm.header?.title ?? "").font(.system(size: 13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                    }
                    Spacer()
                    Button { vm.adderOpen = false } label: {
                        Text(S.done).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.accent)
                            .padding(.leading, 16)
                            .padding(.vertical, 8)
                    }
                    .buttonStyle(Bounce())
                }
                .frame(height: 44)
                .padding(.top, 6)
                Spacer().frame(height: 10)
                SearchField(value: query) { query = $0 }
                Spacer().frame(height: 12)
                TabBar(selected: tab, tabs: [.songs, .genres, .playlists]) {
                    tab = $0
                    leave()
                }
                if let picked {
                    BackButton(title: shownTitle(picked), onClick: leave).offset(x: -4).padding(.top, 4)
                }
                Spacer().frame(height: 8)
            }
            .padding(.horizontal, 20)

            ScrollView {
                LazyVStack(spacing: 0) {
                    if !showingSongs {
                        let groups = (tab == .genres ? vm.genres : vm.playlists.filter { $0.id != vm.openId })
                            .filter { matches(query, shownTitle($0)) }
                        ForEach(groups) { group in
                            GroupRow(group: group, title: shownTitle(group)) {
                                picked = group
                                query = ""
                            }
                        }
                        if groups.isEmpty { EmptyText(S.noResults) }
                    } else if let songs {
                        ForEach(Array(songs.enumerated()), id: \.offset) { i, track in
                            TrackRow(
                                index: i,
                                track: track,
                                subtitle: track.artist,
                                playing: false,
                                animate: false,
                                showDivider: i > 0,
                                coverUrl: .some(vm.api.coverUrl(track.imageId, size: 160)),
                                trailing: {
                                    ZStack {
                                        if vm.adding.contains(track.id) {
                                            ProgressView().controlSize(.small).tint(Palette.textSecondary)
                                        } else if inList.contains(track.id) {
                                            Image(systemName: "checkmark").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.textSecondary)
                                                .accessibilityLabel(S.inPlaylist)
                                        } else {
                                            Image(systemName: "plus").font(.system(size: 20, weight: .medium)).foregroundStyle(Palette.accent)
                                                .accessibilityLabel(S.addToPlaylist)
                                        }
                                    }
                                    .frame(width: 40, height: 40)
                                },
                                onClick: { vm.addToOpen(track) }
                            )
                        }
                        if songs.isEmpty { EmptyText(S.noResults) }
                    } else {
                        ProgressView().tint(Palette.textSecondary).padding(.top, 40)
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 40)
            }
            .scrollDismissesKeyboard(.immediately)
            // Her sekme ve her tür/liste kendi kaydırma konumuyla, baştan açılır.
            .id("\(tab.rawValue)-\(picked?.id ?? "")")
        }
        .background(Palette.bg.ignoresSafeArea())
        .task(id: picked?.id) {
            pickedTracks = nil
            if let picked { pickedTracks = await vm.tracksOf(picked) }
        }
    }
}

private struct GroupRow: View {
    @Environment(AppModel.self) private var vm
    let group: Playlist
    let title: String
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            HStack(spacing: 14) {
                Group {
                    if group.kind == .genre {
                        GenreArtwork(urls: group.covers.map { vm.api.coverUrl($0, size: 160) }, seed: group.title, corner: 8)
                    } else {
                        Artwork(url: vm.api.coverUrl(group, size: 200), seed: group.title, corner: 8)
                    }
                }
                .frame(width: 56, height: 56)
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(.system(size: 17)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                    Text(S.songs(group.trackCount)).font(.system(size: 13)).foregroundStyle(Palette.textSecondary)
                }
                Spacer()
            }
            .padding(.vertical, 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(Bounce(scale: 0.98))
    }
}
