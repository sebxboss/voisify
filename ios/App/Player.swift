import SwiftUI

struct Player: View {
    @Environment(Remote.self) private var remote
    @State private var sheet: Sheet?
    enum Sheet: String, Identifiable { case library, search, next, help; var id: String { rawValue } }
    var body: some View {
        let now = remote.now.flatMap { $0.on ? $0 : nil }, look = Look(remote.now)
        GeometryReader { g in
            let wide = g.size.width > g.size.height // lying next to the keyboard
            let side = wide ? min(g.size.height - 40, g.size.width * 0.42) : min(g.size.width - 48, g.size.height * 0.44)
            let layout = wide ? AnyLayout(HStackLayout(spacing: 32)) : AnyLayout(VStackLayout(spacing: 18))
            layout {
                Pad(now: now).frame(width: side, height: side)
                Controls(now: now, look: look, sheet: $sheet).frame(maxWidth: 520)
            }
            .padding(.horizontal, 24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .overlay(alignment: .top) { Notice(look: look) { sheet = .help } }
        .background {
            ZStack {
                look.bg
                Color.clear.overlay { AsyncImage(url: now?.cover.flatMap(URL.init(string:))) { $0.resizable().scaledToFill() } placeholder: { Color.clear } }.clipped().blur(radius: 50, opaque: true).opacity(0.5)
                LinearGradient(colors: [look.deep.opacity(0.4), look.bg.opacity(0.88)], startPoint: .top, endPoint: .bottom)
            }.ignoresSafeArea().accessibilityHidden(true)
        }
        .sheet(item: $sheet) { s in
            Group {
                switch s {
                case .library: Library()
                case .search: Search()
                case .next: UpNext()
                case .help: Pair()
                }
            }.presentationDragIndicator(.visible).tint(look.lavender)
        }
    }
}

/// The cover is the largest button there is: a tap plays or pauses, a swipe changes the song. For a thumb that cannot look.
private struct Pad: View {
    let now: Now?
    @Environment(Remote.self) private var remote
    @State private var shift: CGFloat = 0
    @State private var felt = 0
    var body: some View {
        Cover(url: now?.cover, round: 28)
            .overlay { if let now, !now.playing { RoundedRectangle(cornerRadius: 28, style: .continuous).fill(.black.opacity(0.45)).overlay { Image(systemName: "play.fill").font(.system(size: 54)).foregroundStyle(Color.ink) } } }
            .shadow(color: .black.opacity(0.45), radius: 24, y: 12)
            .offset(x: shift)
            .onTapGesture { felt += 1; remote.press("toggle") }
            .gesture(DragGesture(minimumDistance: 20)
                .onChanged { shift = $0.translation.width * 0.4 }
                .onEnded { d in
                    if abs(d.translation.width) > 60 { felt += 1; remote.press(d.translation.width < 0 ? "next" : "previous") }
                    withAnimation(.spring(duration: 0.3)) { shift = 0 }
                })
            .sensoryFeedback(.impact, trigger: felt)
    }
}

/// A line to drag on. The V is the same one as on the PC.
private struct Track: View {
    let value: Double, label: String, said: String, color: Color
    var moved: (Double) -> Void = { _ in }
    let left: (Double) -> Void
    @State private var finger: Double?
    var body: some View {
        GeometryReader { g in
            Canvas { c, s in
                let x = min(max(finger ?? value, 0), 1) * s.width, y = s.height / 2
                c.fill(Path(roundedRect: CGRect(x: 0, y: y - 2.5, width: s.width, height: 5), cornerRadius: 2.5), with: .color(color.opacity(0.22)))
                c.fill(Path(roundedRect: CGRect(x: 0, y: y - 2.5, width: x, height: 5), cornerRadius: 2.5), with: .color(color))
                var v = Path()
                v.move(to: CGPoint(x: x - 9, y: y - 10)); v.addLine(to: CGPoint(x: x, y: y + 9)); v.addLine(to: CGPoint(x: x + 9, y: y - 10))
                c.stroke(v, with: .color(.ink), style: StrokeStyle(lineWidth: 4, lineCap: .round, lineJoin: .round))
            }
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { d in let v = min(max(d.location.x / max(g.size.width, 1), 0), 1); finger = v; moved(v) }
                .onEnded { d in finger = nil; left(min(max(d.location.x / max(g.size.width, 1), 0), 1)) })
        }
        .frame(height: 44)
        .accessibilityElement()
        .accessibilityLabel(label)
        .accessibilityValue(said)
        .accessibilityAdjustableAction { d in left(min(max(value + (d == .increment ? 0.05 : -0.05), 0), 1)) }
    }
}

private struct Controls: View {
    let now: Now?, look: Look
    @Binding var sheet: Player.Sheet?
    @Environment(Remote.self) private var remote
    @State private var sent = Date.distantPast
    var body: some View {
        VStack(spacing: 6) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(now?.name ?? "Nothing plays yet").font(.geist(24, "SemiBold")).foregroundStyle(Color.ink)
                    Text(now?.by ?? "Pick something from your library.").font(.geist(16, "Regular")).foregroundStyle(Color.muted)
                }.lineLimit(1).frame(maxWidth: .infinity, alignment: .leading).accessibilityElement(children: .combine)
                if let now, now.uri.hasPrefix("spotify:track:") { key(now.liked == true ? "heart.fill" : "heart", now.liked == true ? "Remove from Liked Songs" : "Like", on: now.liked == true) { remote.like() }.frame(width: 48) }
            }
            TimelineView(.periodic(from: .now, by: 0.5)) { t in
                let ms: Double = now?.ms ?? 0, at: Double = now == nil ? 0 : remote.at(t.date)
                VStack(spacing: 0) {
                    Track(value: at / max(ms, 1), label: "Position", said: clock(at), color: look.electric) { remote.seek($0 * ms) }
                    HStack { Text(clock(at)); Spacer(); Text(now?.quality ?? ""); Spacer(); Text(clock(ms)) }.font(.geist(13, "Regular").monospacedDigit()).foregroundStyle(Color.muted).accessibilityHidden(true)
                }
            }
            HStack(spacing: 0) {
                key("shuffle", "Shuffle", on: now?.shuffle == true) { remote.press("shuffle") }
                key("backward.end.fill", "Previous", 26) { remote.press("previous") }
                Button { remote.press("toggle") } label: {
                    Image(systemName: now?.playing == true ? "pause.fill" : "play.fill").font(.system(size: 30)).foregroundStyle(look.bg)
                        .frame(width: 78, height: 78).background(Color.ink, in: RoundedRectangle(cornerRadius: 24, style: .continuous))
                }.accessibilityLabel(now?.playing == true ? "Pause" : "Play")
                key("forward.end.fill", "Next", 26) { remote.press("next") }
                key(now?.repeat == 2 ? "repeat.1" : "repeat", ["Repeat: off", "Repeat: all", "Repeat: this song"][min(max(now?.repeat ?? 0, 0), 2)], on: (now?.repeat ?? 0) > 0) { remote.press("repeat") }
            }.padding(.vertical, 6)
            HStack(spacing: 12) {
                let most = max(remote.now?.most ?? 100, 1), v = remote.now?.volume ?? 0
                Image(systemName: v == 0 ? "speaker.slash.fill" : "speaker.wave.2.fill").foregroundStyle(Color.muted).frame(width: 26).accessibilityHidden(true)
                Track(value: v / most, label: "Volume", said: "\(Int(v)) percent", color: look.lavender, moved: { x in
                    if Date().timeIntervalSince(sent) > 0.08 { sent = Date(); remote.volume(x * most) } // a finger moves faster than anybody can hear
                }) { remote.volume($0 * most) }
            }
            HStack(spacing: 0) {
                key("books.vertical.fill", "Library") { sheet = .library }
                key("magnifyingglass", "Search") { sheet = .search }
                key("list.bullet", "Up next") { sheet = .next }
            }
        }
        .disabled(remote.line != .on)
        .opacity(remote.line == .on ? 1 : 0.5)
    }
    private func key(_ icon: String, _ label: String, _ size: CGFloat = 21, on: Bool = false, _ act: @escaping () -> Void) -> some View {
        Button(action: act) { Image(systemName: icon).font(.system(size: size, weight: .medium)).foregroundStyle(on ? look.lavender : Color.ink.opacity(0.85)).frame(maxWidth: .infinity, minHeight: 52).contentShape(Rectangle()) }
            .accessibilityLabel(label).accessibilityAddTraits(on ? .isSelected : [])
    }
    private func clock(_ ms: Double) -> String { let s = Int(ms / 1000); return String(format: "%d:%02d", s / 60, s % 60) }
}

/// What is in the way, or what the PC has just said.
private struct Notice: View {
    let look: Look, help: () -> Void
    @Environment(Remote.self) private var remote
    private var trouble: String? {
        switch remote.line {
        case .refused: "Your PC has a new code. Scan it again: Settings, iPhone remote."
        case .searching, .none: "Looking for VOISIFY on your PC…"
        case .on: remote.now.flatMap { $0.trouble.isEmpty ? nil : $0.trouble }
        }
    }
    var body: some View {
        if let t = trouble ?? remote.said ?? remote.now.flatMap({ $0.device.isEmpty ? nil : "Playing on \($0.device)" }) {
            Button(action: help) {
                Text(t).font(.geist(14)).foregroundStyle(Color.ink).multilineTextAlignment(.center).padding(.horizontal, 18).padding(.vertical, 11)
                    .background(look.bg.opacity(0.85), in: Capsule()).overlay(Capsule().stroke(look.lavender.opacity(0.25)))
            }
            .disabled(remote.line == .on)
            .padding(.horizontal, 20).padding(.top, 6)
            .task(id: remote.said) { if let s = remote.said, (try? await Task.sleep(for: .seconds(4))) != nil { remote.read(s) } }
        }
    }
}
