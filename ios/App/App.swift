// VOISIFY on the iPhone: a remote control for VOISIFY on the PC. Made to be used without looking while a game runs on the screen above it.
import SwiftUI

@main struct VoisifyApp: App {
    @State private var remote = Remote()
    @Environment(\.scenePhase) private var phase
    var body: some Scene {
        WindowGroup {
            Group { if remote.place == nil { Pair() } else { Player() } }
                .environment(remote)
                .preferredColorScheme(.dark)
                .onOpenURL { remote.pair($0) } // the camera opened the code
                .onChange(of: phase, initial: true) { _, p in if p == .active { remote.start() } else if p == .background { remote.stop() } }
        }
    }
}

/// The PC's colors, which follow the cover.
struct Look {
    let bg: Color, deep: Color, electric: Color, lavender: Color
    init(_ now: Now?) {
        let c = now.map(\.colors).flatMap { $0.count == 4 ? $0 : nil } ?? [0x07060B, 0x4C1D95, 0xA855F7, 0xC4B5FD]
        func rgb(_ n: Int) -> Color { Color(red: Double(n >> 16 & 255) / 255, green: Double(n >> 8 & 255) / 255, blue: Double(n & 255) / 255) }
        (bg, deep, electric, lavender) = (rgb(c[0]), rgb(c[1]), rgb(c[2]), rgb(c[3]))
    }
}
extension Color {
    static let ink = Color(red: 0.961, green: 0.953, blue: 1), muted = Color(red: 0.741, green: 0.714, blue: 0.8)
}
extension Font {
    static func geist(_ size: CGFloat, _ weight: String = "Medium") -> Font { .custom("Geist-" + weight, size: size, relativeTo: size > 20 ? .title2 : .body) }
}

struct Cover: View {
    let url: String?, round: CGFloat
    var icon = "music.note"
    var body: some View {
        RoundedRectangle(cornerRadius: round, style: .continuous).fill(.white.opacity(0.07))
            .overlay { Image(systemName: icon).foregroundStyle(Color.muted.opacity(0.6)) }
            .overlay { AsyncImage(url: url.flatMap(URL.init(string:))) { $0.resizable().scaledToFill() } placeholder: { Color.clear } }
            .clipShape(RoundedRectangle(cornerRadius: round, style: .continuous))
            .accessibilityHidden(true)
    }
}

/// How the iPhone meets the PC. Also the help for when it does not find it.
struct Pair: View {
    @Environment(Remote.self) private var remote
    private let steps = ["On your PC, open VOISIFY, then Settings, iPhone remote, and switch it on.", "Open the Camera of this iPhone and point it at the code on the PC.", "Tap “Open in VOISIFY”. Allow the local network when the iPhone asks."]
    var body: some View {
        let look = Look(nil)
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                Text("Connect to your PC").font(.geist(32, "SemiBold")).foregroundStyle(Color.ink).padding(.top, 56)
                ForEach(Array(steps.enumerated()), id: \.offset) { n, t in
                    HStack(alignment: .firstTextBaseline, spacing: 16) {
                        Text("\(n + 1)").font(.geist(17, "SemiBold")).foregroundStyle(look.lavender)
                        Text(t).font(.geist(17, "Regular")).foregroundStyle(Color.ink)
                    }.accessibilityElement(children: .combine)
                }
                Text("The PC is not found? Both have to be in the same Wi-Fi, without a VPN, and VOISIFY has to be open on the PC. On this iPhone, look in Settings, Privacy & Security, Local Network: VOISIFY has to be on.")
                    .font(.geist(15, "Regular")).foregroundStyle(Color.muted)
                if let t = remote.said { Text(t).font(.geist(15)).foregroundStyle(look.lavender) }
                if remote.place != nil { Button("Forget this PC") { remote.forget() }.font(.geist(16)).foregroundStyle(look.lavender).frame(minHeight: 44) }
                HStack(spacing: 6) { Text("Made by SebX  ·"); Link("Discord", destination: URL(string: "https://discord.gg/qf75pp4BBE")!).foregroundStyle(look.lavender) }.font(.geist(13, "Regular")).foregroundStyle(Color.muted)
            }.padding(.horizontal, 28).padding(.bottom, 28).frame(maxWidth: 560, alignment: .leading).frame(maxWidth: .infinity)
        }
        .background { ZStack { look.bg; LinearGradient(colors: [look.deep.opacity(0.55), .clear], startPoint: .bottom, endPoint: .center) }.ignoresSafeArea() }
    }
}
