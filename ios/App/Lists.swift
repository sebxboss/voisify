import SwiftUI

extension Row { static let liked = Row(uri: "liked", name: "Liked Songs", by: "", cover: nil, ms: 0, kind: "liked", total: nil) }

private struct Line: View {
    let row: Row
    var on = false
    let look: Look
    var body: some View {
        HStack(spacing: 14) {
            Cover(url: row.cover, round: row.kind == "artist" ? 24 : 10, icon: ["liked": "heart.fill", "artist": "person.fill"][row.kind] ?? "music.note").frame(width: 48, height: 48)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.name).font(.geist(16)).foregroundStyle(on ? look.lavender : Color.ink)
                let t = row.kind == "track" ? row.by : [["artist": "Artist", "album": "Album"][row.kind] ?? "", row.by, row.total.map { "\($0) songs" } ?? ""].filter { !$0.isEmpty }.joined(separator: " · ")
                if !t.isEmpty { Text(t).font(.geist(14, "Regular")).foregroundStyle(Color.muted) }
            }.lineLimit(1)
            Spacer(minLength: 0)
        }.contentShape(Rectangle()).accessibilityElement(children: .combine)
    }
}

/// Songs, playlists or whatever was found, in the order VOISIFY shows them on the PC.
private struct ListPage: View {
    let key: String, name: String
    @Environment(Remote.self) private var remote
    var body: some View {
        let l = remote.lists[key] ?? Listing(rows: [], busy: !key.isEmpty), look = Look(remote.now)
        List {
            Group {
                if key == "playlists" { NavigationLink(value: Row.liked) { Line(row: .liked, look: look) } }
                else if !key.isEmpty && !key.hasPrefix("search:") {
                    HStack(spacing: 10) {
                        Button { remote.play(key, name: name) } label: { Label("Play", systemImage: "play.fill").frame(maxWidth: .infinity, minHeight: 32) }.buttonStyle(.borderedProminent).foregroundStyle(look.bg)
                        Button { remote.play(key, name: name, mixed: true) } label: { Label("Shuffle", systemImage: "shuffle").frame(maxWidth: .infinity, minHeight: 32) }.buttonStyle(.bordered)
                    }.font(.geist(16)).tint(look.lavender)
                }
                if let t = l.sorted { Text("Sorted by \(t.lowercased()), as on your PC").font(.geist(13, "Regular")).foregroundStyle(Color.muted) }
                if let t = l.note { Text(t).font(.geist(13, "Regular")).foregroundStyle(Color.muted) }
                ForEach(Array(l.rows.enumerated()), id: \.offset) { n, r in
                    Group {
                        if r.kind == "track" {
                            Button { remote.play(key, name: name, n) } label: { Line(row: r, on: r.uri == remote.now?.uri, look: look) }
                                .contextMenu { Button("Play next", systemImage: "text.insert") { remote.add(r) } }
                        } else { NavigationLink(value: r) { Line(row: r, look: look) } }
                    }.onAppear { if n == l.rows.count - 1 { remote.more(key) } }
                }
                if l.busy { ProgressView().frame(maxWidth: .infinity) } else if let t = l.error { Text(t).font(.geist(15, "Regular")).foregroundStyle(Color.muted) }
                else if l.rows.isEmpty && !key.isEmpty { Text("Nothing here.").font(.geist(15, "Regular")).foregroundStyle(Color.muted) }
            }.listRowBackground(Color.clear).listRowSeparator(.hidden)
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(look.bg)
        .navigationTitle(name)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: key) { if !key.isEmpty { remote.show(key, name) } } // again when coming back: the PC keeps only the list on the screen up to date
        .refreshable { remote.again() }
    }
}

struct Library: View {
    var body: some View { NavigationStack { ListPage(key: "playlists", name: "Library").navigationDestination(for: Row.self) { ListPage(key: $0.uri, name: $0.name) } } }
}

struct Search: View {
    @State private var text = ""
    @State private var sent = ""
    var body: some View {
        NavigationStack {
            ListPage(key: sent.count > 1 ? "search:" + sent : "", name: "Search").navigationDestination(for: Row.self) { ListPage(key: $0.uri, name: $0.name) }
                .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: "Songs, artists, albums")
                .onSubmit(of: .search) { sent = text.trimmingCharacters(in: .whitespaces) }
                .task(id: text) { if (try? await Task.sleep(for: .milliseconds(650))) != nil { sent = text.trimmingCharacters(in: .whitespaces) } } // every question counts against the key's quota
        }
    }
}

struct UpNext: View {
    @Environment(Remote.self) private var remote
    var body: some View {
        let look = Look(remote.now)
        NavigationStack {
            List {
                Group {
                    ForEach(Array(remote.next.enumerated()), id: \.offset) { n, r in Button { remote.jump(n) } label: { Line(row: r, look: look) } }
                    if remote.next.isEmpty { Text("Nothing is lined up.").font(.geist(15, "Regular")).foregroundStyle(Color.muted) }
                }.listRowBackground(Color.clear).listRowSeparator(.hidden)
            }.listStyle(.plain).scrollContentBackground(.hidden).background(look.bg).navigationTitle("Up next").navigationBarTitleDisplayMode(.inline)
        }
    }
}
