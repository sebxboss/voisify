// What VOISIFY on the PC says, and what can be asked of it. Nothing is decided here: the PC plays, the iPhone shows.
import Foundation
import Observation

struct Row: Decodable, Hashable {
    let uri: String, name: String, by: String, cover: String?, ms: Double, kind: String, total: Int?
}
struct Now: Decodable {
    let uri: String, name: String, by: String, album: String, cover: String?, ms: Double
    let on: Bool, playing: Bool, waiting: Bool, shuffle: Bool, `repeat`: Int, most: Double, liked: Bool?, quality: String, device: String, trouble: String, colors: [Int]
    var volume: Double, at: Double
}
/// A playlist, an album, search results… as far as the PC has them.
struct Listing {
    var rows: [Row] = [], head: Row?, total: Int?, more = false, busy = true, error: String?, note: String?, sorted: String?
}
private struct News: Decodable {
    let now: Now?, next: [Row]?, said: String?, addresses: [String]?
    let list: String?, from: Int?, rows: [Row]?, head: Row?, total: Int?, more: Bool?, busy: Bool?, error: String?, note: String?, sorted: String?
}

/// Everything in here happens on the main thread.
@Observable final class Remote {
    enum Line { case none, searching, on, refused }
    private(set) var line = Line.none
    private(set) var now: Now?
    private(set) var next: [Row] = []
    private(set) var lists: [String: Listing] = [:]
    private(set) var said: String?
    private(set) var place: Place?
    @ObservationIgnored private var session: Session?
    @ObservationIgnored private var told = Date()
    @ObservationIgnored private var host = ""
    @ObservationIgnored private var open: (String, String)?
    @ObservationIgnored private let store: UserDefaults

    init(store: UserDefaults = .standard) {
        self.store = store
        place = store.data(forKey: "place").flatMap { try? JSONDecoder().decode(Place.self, from: $0) }
    }
    /// The code from the PC's Settings, brought here by the camera.
    func pair(_ url: URL) {
        guard let p = Place(url) else { said = "This is not a code from VOISIFY."; return }
        forget(); keep(p); start()
    }
    func forget() { stop(); keep(nil); (now, next, lists, open) = (nil, [], [:], nil) }
    private func keep(_ p: Place?) { place = p; store.set(p.flatMap { try? JSONEncoder().encode($0) }, forKey: "place") }

    /// While the app is on the screen. In the background iOS lets no app keep a line open.
    func start() {
        guard session == nil, let place else { return }
        line = .searching
        var s: Session?
        s = Session(place) { [weak self] e in DispatchQueue.main.async { if let self, let s, self.session === s { self.hear(e) } } }
        session = s
    }
    func stop() { session?.stop(); session = nil; line = .none }

    private func hear(_ e: Session.Event) {
        switch e {
        case .searching: if line != .refused { line = .searching }
        case .refused: line = .refused
        case .connected(let h): line = .on; host = h; if let o = open { show(o.0, o.1) }
        case .news(let d):
            guard let n = try? JSONDecoder().decode(News.self, from: d) else { return }
            if let x = n.now { now = x; told = Date() }
            if let x = n.next { next = x }
            if let x = n.said { said = x }
            if let x = n.addresses, var p = place { p.hosts = [host] + x.filter { $0 != host }; if p != place { keep(p) } } // found again when the router gives the PC another address
            if let k = n.list, let from = n.from, let rows = n.rows {
                let old = lists[k]?.rows ?? []
                guard from <= old.count else { return }
                lists[k] = Listing(rows: old.prefix(from) + rows, head: n.head ?? lists[k]?.head, total: n.total, more: n.more ?? false, busy: n.busy ?? false, error: n.error, note: n.note, sorted: n.sorted)
            }
        }
    }
    func read(_ text: String) { if said == text { said = nil } }

    /// Where the song is at `t`: the PC tells it only when something changes.
    func at(_ t: Date = Date()) -> Double {
        guard let n = now else { return 0 }
        return min(max(n.at + (n.playing && !n.waiting ? t.timeIntervalSince(told) * 1000 : 0), 0), max(n.ms, 1))
    }

    // what the buttons do
    func press(_ what: String, _ more: [String: Any] = [:]) {
        if let d = try? JSONSerialization.data(withJSONObject: more.merging(["do": what]) { a, _ in a }) { session?.send(d) }
    }
    func seek(_ ms: Double) { now?.at = ms; told = Date(); press("seek", ["ms": ms.rounded()]) }
    func volume(_ v: Double) { now?.volume = v; press("volume", ["to": Int(v.rounded())]) }
    func like() { if let n = now { press("like", ["uri": n.uri, "on": n.liked != true]) } }
    func jump(_ n: Int) { if next.indices.contains(n) { press("jump", ["n": n, "uri": next[n].uri]) } }
    func add(_ r: Row) { press("add", ["uri": r.uri, "name": r.name]) }
    /// Shows a list: "playlists", "liked", "search:…" or the address of one. The PC keeps telling about the one shown last.
    func show(_ key: String, _ name: String = "") { open = (key, name); if lists[key] == nil { lists[key] = Listing() } else { lists[key]!.busy = true }; press("open", ["list": key, "name": name]) }
    func more(_ key: String) { if open?.0 == key, lists[key]?.more == true, lists[key]?.busy == false { press("more") } }
    func again() { press("again") }
    /// From song `n` of a list on, or all of it.
    func play(_ key: String, name: String = "", _ n: Int? = nil, mixed: Bool = false) {
        var a: [String: Any] = ["list": key, "name": name, "mixed": mixed]
        if let n, let r = lists[key]?.rows, r.indices.contains(n) { a["n"] = n; a["uri"] = r[n].uri }
        press("play", a)
    }
}
