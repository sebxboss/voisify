// Runs the iPhone app's own connection code against a VOISIFY that is running: check <voisify://pair?…>. Started by tests/remote.mjs swift.
import Foundation
@testable import Core

func hex(_ d: Data) -> String { d.map { String(format: "%02x", $0) }.joined() }
func fail(_ t: String) -> Never { print("FAIL", t); exit(1) }
func check(_ ok: Bool, _ t: String) { if !ok { fail(t) } }

// the same numbers as in src/phone.rs: both sides have to come to the same bytes
var a = Seal(to: "to pc", secret: Data(repeating: 7, count: 32), phone: Data(repeating: 1, count: 16), pc: Data(repeating: 2, count: 16)), b = a
let x = try a.close(Data("{}".utf8)), y = try a.close(Data("{}".utf8))
check(hex(x) == "000000125c25e3500f4f0e59c7dc8ea54ac7587d52b4" && hex(y) == "00000012d5158e7d8b3c91b4d8860d281b969f7fae1b", "other bytes than the PC")
check(try b.open(x.dropFirst(4)) == Data("{}".utf8), "its own message")
check((try? b.open(x.dropFirst(4))) == nil, "the same message twice")
for t in ["voisify://pair", "voisify://pair?k=AAAA&p=1&a=1.1.1.1", "https://pair?k=\(String(repeating: "A", count: 43))&p=1&a=1.1.1.1", "voisify://pair?k=\(String(repeating: "A", count: 43))&p=0&a=1.1.1.1", "voisify://pair?k=\(String(repeating: "A", count: 43))&p=5&a="] { check(Place(URL(string: t)!) == nil, t) }

let store = UserDefaults(suiteName: "voisify-check-\(getpid())")!, remote = Remote(store: store), args = CommandLine.arguments
/// Asks on the main thread, where the screen would ask, until it is so.
func until(_ t: String, _ s: Double = 12, _ f: @escaping () -> Bool) { let end = Date() + s; while !DispatchQueue.main.sync(execute: f) { if Date() > end { fail("timed out: " + t) }; usleep(30000) } }
func now<T>(_ f: () -> T) -> T { DispatchQueue.main.sync(execute: f) }
func say(_ t: String) { print(t); fflush(stdout) } // the test around it waits for some of these
func hear(_ t: String) { check(readLine() == t, t) }

Thread {
    now { remote.start(); check(remote.line == .none, "nothing to connect to yet"); remote.pair(URL(string: "voisify://pair?k=\(String(repeating: "A", count: 43))&p=\(Place(URL(string: args[1])!)!.port)&a=127.0.0.1")!) }
    until("a code that is out of date") { remote.line == .refused }
    now { remote.pair(URL(string: args[1])!) }
    until("connected") { remote.line == .on && remote.now != nil && !remote.next.isEmpty }
    until("the way back is known") { remote.place!.hosts.count > 1 && remote.place!.hosts[0] == "127.0.0.1" }
    check(Remote(store: store).place == now { remote.place }, "and survives a restart")
    now { remote.show("playlists") }; until("playlists") { remote.lists["playlists"]?.busy == false && remote.lists["playlists"]!.rows.count == 10 }
    let key = now { remote.lists["playlists"]!.rows[0].uri }
    now { remote.show(key, "Ranked grind") }; until("its songs") { remote.lists[key]?.busy == false && remote.lists[key]!.rows.count == 49 && remote.lists[key]!.head?.name == "Ranked grind" }
    now { remote.more(key) }; until("more of them") { remote.lists[key]!.rows.count == 99 }
    now { remote.play(key, 1) }; until("plays") { remote.now!.playing && !remote.now!.waiting && remote.now!.uri == "spotify:track:t1" }
    until("what comes next") { remote.next.first?.uri == "spotify:track:t2" }; usleep(900000)
    let p = now { remote.at() }; usleep(700000); check(now { remote.at() } - p > 500, "the clock runs")
    now { remote.jump(1) }; until("a jump") { remote.now!.uri == "spotify:track:t4" && !remote.now!.waiting }; usleep(900000)
    now { remote.seek(61000) }; check(abs(now { remote.at() } - 61000) < 300, "the line stays where the finger left it"); usleep(400000); check(now { remote.at() } > 61000 && now { remote.at() } < 64000, "seek")
    now { for v in stride(from: 80.0, through: 30.0, by: -5) { remote.volume(v) } }; usleep(600000); check(now { remote.now!.volume } == 30, "volume")
    now { remote.press("toggle") }; until("pause") { !remote.now!.playing }
    now { remote.show("search:violet") }; until("search") { (remote.lists["search:violet"]?.rows.count ?? 0) > 10 }
    say("restart"); hear("gone"); until("notices that the PC is gone", 20) { remote.line == .searching }; hear("back"); until("finds it again", 20) { remote.line == .on }
    now { remote.stop(); check(remote.line == .none, "in the background"); remote.start() }; until("back on the screen") { remote.line == .on }
    now { remote.press("volume", ["to": 45]) }; until("still works") { remote.now?.volume == 45 }
    now { remote.forget() }; check(Remote(store: store).place == nil, "forgets"); say("ok"); exit(0)
}.start()
dispatchMain()
