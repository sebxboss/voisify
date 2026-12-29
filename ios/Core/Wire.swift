// The connection to VOISIFY on the PC. How the messages look is written down in src/phone.rs.
import Foundation
#if canImport(CryptoKit)
import CryptoKit
#else
import Crypto
#endif
#if canImport(Darwin)
import Darwin
#else
import Glibc
#endif

/// One direction of a connection. Both sides count the messages, so none can be left out, repeated or swapped.
struct Seal {
    let key: SymmetricKey
    private var n: UInt64 = 0
    init(to: String, secret: Data, phone: Data, pc: Data) { key = SymmetricKey(data: SHA256.hash(data: Data(to.utf8) + secret + phone + pc)) }
    private mutating func nonce() throws -> ChaChaPoly.Nonce {
        defer { n += 1 }
        return try ChaChaPoly.Nonce(data: Data(count: 4) + withUnsafeBytes(of: n.bigEndian) { Data($0) })
    }
    mutating func close(_ plain: Data) throws -> Data {
        let b = try ChaChaPoly.seal(plain, using: key, nonce: nonce()), c = b.ciphertext + b.tag
        return withUnsafeBytes(of: UInt32(c.count).bigEndian) { Data($0) } + c
    }
    mutating func open(_ sealed: Data) throws -> Data {
        guard sealed.count >= 16 else { throw Broken.line }
        return try ChaChaPoly.open(ChaChaPoly.SealedBox(nonce: nonce(), ciphertext: sealed.dropLast(16), tag: sealed.suffix(16)), using: key)
    }
}
enum Broken: Error { case line, refused }

/// How to reach the PC: what its code says, and later what it tells itself.
struct Place: Codable, Equatable {
    var secret: Data, port: UInt16, hosts: [String]
    /// voisify://pair?k=<secret>&p=<port>&a=<address>,<address>…
    init?(_ url: URL) {
        guard url.scheme?.lowercased() == "voisify", url.host == "pair", let q = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems else { return nil }
        let get = { (k: String) in q.first { $0.name == k }?.value ?? "" }
        let b64 = get("k").replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        guard let s = Data(base64Encoded: b64 + String(repeating: "=", count: (4 - b64.count % 4) % 4)), s.count == 32, let p = UInt16(get("p")), p > 0 else { return nil }
        let a = get("a").split(separator: ",").map(String.init)
        guard !a.isEmpty else { return nil }
        (secret, port, hosts) = (s, p, a)
    }
}

/// Keeps a connection up until it is told to stop: tries every address, and starts over when the line breaks.
final class Session {
    enum Event { case searching, connected(String), refused, news(Data) }
    private let place: Place, hear: (Event) -> Void
    private let out = DispatchQueue(label: "voisify.out"), lock = NSLock()
    private var stopped = false, line: Int32 = -1, to: Seal?

    /// `hear` is called on a thread of its own.
    init(_ place: Place, hear: @escaping (Event) -> Void) { (self.place, self.hear) = (place, hear); Thread { [self] in run() }.start(); beat() }
    func stop() { lock.withLock { stopped = true; if line >= 0 { shutdown(line, Int32(SHUT_RDWR)) } } }
    func send(_ json: Data) {
        out.async { [self] in
            let fd = lock.withLock { stopped ? -1 : line }
            guard fd >= 0, let b = try? to?.close(json) else { return }
            if !write(fd, b) { shutdown(fd, Int32(SHUT_RDWR)) } // the reading side notices and starts over
        }
    }
    private var over: Bool { lock.withLock { stopped } }
    /// The PC answers every one of these. When nothing comes for a while, the line is dead, whatever the network says.
    private func beat() { DispatchQueue.global().asyncAfter(deadline: .now() + 4) { [weak self] in guard let self, !self.over else { return }; self.send(Data(#"{"do":"ping"}"#.utf8)); self.beat() } }

    private func run() {
        var hosts = place.hosts
        while !over {
            hear(.searching)
            var no = false
            for h in hosts {
                if over { return }
                guard let fd = dial(h) else { continue }
                do { try talk(fd, h) } catch Broken.refused { no = true } catch {}
                lock.withLock { line = -1 }
                out.sync { to = nil } // nobody writes to it any more
                close(fd)
                hosts.removeAll { $0 == h }; hosts.insert(h, at: 0)
                break
            }
            if over { return }
            if no { hear(.refused) }
            Thread.sleep(forTimeInterval: no ? 3 : 1)
        }
    }
    private func talk(_ fd: Int32, _ host: String) throws {
        let mine = Data((0..<16).map { _ in UInt8.random(in: 0...255) }) // Swift's own generator is a cryptographic one
        guard write(fd, Data("VOISIFY1".utf8) + mine) else { throw Broken.line }
        let its = try read(fd, 16)
        var from = Seal(to: "to phone", secret: place.secret, phone: mine, pc: its)
        out.sync { to = Seal(to: "to pc", secret: place.secret, phone: mine, pc: its) }
        lock.withLock { line = stopped ? -1 : fd }
        if over { return }
        send(Data(#"{"do":"ping"}"#.utf8))
        var known = false
        while true {
            let l: Data
            do { l = try read(fd, 4) } catch { throw known || over ? Broken.line : Broken.refused } // whoever has the wrong secret is hung up on without a word
            let n = l.reduce(0) { $0 << 8 | Int($1) }
            guard n < 32 << 20, let news = try? from.open(read(fd, n)) else { throw known ? Broken.line : Broken.refused }
            if !known { known = true; hear(.connected(host)) }
            hear(.news(news))
        }
    }

    // Plain sockets instead of Apple's Network framework: they are the same on Linux, where this file is tested against the real VOISIFY.
    private func dial(_ host: String) -> Int32? {
        #if canImport(Darwin)
        let stream = SOCK_STREAM
        #else
        let stream = Int32(SOCK_STREAM.rawValue)
        #endif
        var hint = addrinfo(), list: UnsafeMutablePointer<addrinfo>?
        (hint.ai_family, hint.ai_socktype) = (AF_INET, stream)
        guard getaddrinfo(host, String(place.port), &hint, &list) == 0, let a = list else { return nil }
        defer { freeaddrinfo(list) }
        let fd = socket(AF_INET, stream, 0)
        guard fd >= 0 else { return nil }
        var on: Int32 = 1
        #if canImport(Darwin)
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
        #endif
        setsockopt(fd, Int32(IPPROTO_TCP), TCP_NODELAY, &on, socklen_t(MemoryLayout<Int32>.size))
        // an address of yesterday does not answer at all, so connecting gets a limit of its own
        let flags = fcntl(fd, F_GETFL, 0)
        _ = fcntl(fd, F_SETFL, flags | O_NONBLOCK)
        var good = connect(fd, a.pointee.ai_addr, a.pointee.ai_addrlen) == 0
        if !good && errno == EINPROGRESS {
            var p = pollfd(fd: fd, events: Int16(POLLOUT), revents: 0), e: Int32 = 0, n = socklen_t(MemoryLayout<Int32>.size)
            good = poll(&p, 1, 2000) == 1 && getsockopt(fd, SOL_SOCKET, SO_ERROR, &e, &n) == 0 && e == 0
        }
        guard good else { close(fd); return nil }
        _ = fcntl(fd, F_SETFL, flags)
        var wait = timeval(tv_sec: 12, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &wait, socklen_t(MemoryLayout<timeval>.size))
        wait.tv_sec = 5
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &wait, socklen_t(MemoryLayout<timeval>.size))
        return fd
    }
    private func read(_ fd: Int32, _ n: Int) throws -> Data {
        var b = Data(count: n), at = 0
        while at < n {
            let k = b.withUnsafeMutableBytes { recv(fd, $0.baseAddress! + at, n - at, 0) }
            if k > 0 { at += k } else if k < 0 && errno == EINTR { continue } else { throw Broken.line }
        }
        return b
    }
    private func write(_ fd: Int32, _ b: Data) -> Bool {
        #if canImport(Darwin)
        let quiet: Int32 = 0
        #else
        let quiet = Int32(MSG_NOSIGNAL)
        #endif
        var at = 0
        while at < b.count {
            let k = b.withUnsafeBytes { Foundation.send(fd, $0.baseAddress! + at, b.count - at, quiet) }
            if k > 0 { at += k } else if k < 0 && errno == EINTR { continue } else { return false }
        }
        return true
    }
}
