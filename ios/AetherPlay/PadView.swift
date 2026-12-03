import SwiftUI
import UIKit

// Controller screen: a halo of the console colour (or the cover), the controls,
// and every finger turned into a controller state. Port of PadScreen.kt.

enum Backdrop: String { case controller, cover }

/// How buttons are drawn (Personnaliser > Style): the console's colours by default.
enum ButtonStyle: String, CaseIterable, Codable {
    case original, contrast, outline
    var label: String {
        switch self {
        case .original: return "Origine"
        case .contrast: return "Contraste élevé"
        case .outline: return "Contour"
        }
    }
}

private let contrastFill = Color(argb: 0xFFF2F2F5)
private let contrastText = Color(argb: 0xFF111114)

/// What the fingers currently press, for drawing.
final class PadTouches: ObservableObject {
    @Published var pressed: UInt32 = 0
    @Published var axisDown: Set<Int> = []
    @Published var sticks: [Int: CGPoint] = [:]
}

// MARK: - Geometry (shared by drawing and touch)

private func controlPoint(_ c: Control, _ size: CGSize) -> CGPoint {
    CGPoint(x: c.center.x * size.width, y: c.center.y * size.height)
}

func screenRect(_ area: ScreenArea, _ image: CGSize, _ size: CGSize) -> CGRect {
    let aw = (area.x1 - area.x0) * size.width
    let ah = (area.y1 - area.y0) * size.height
    let scale = min(aw / image.width, ah / image.height)
    let iw = image.width * scale, ih = image.height * scale
    return CGRect(x: area.x0 * size.width + (aw - iw) / 2, y: area.y0 * size.height + (ah - ih) / 2, width: iw, height: ih)
}

private func hitButton(_ c: Control, _ p: CGPoint, _ size: CGSize) -> Bool {
    guard case let .button(_, _, x, y, r0, _, _, pill, _, _) = c else { return false }
    let cx = x * size.width, cy = y * size.height, r = r0 * size.height
    if pill { return abs(p.x - cx) <= r * 2.4 && abs(p.y - cy) <= r * 1.5 }
    return hypot(p.x - cx, p.y - cy) <= r * 1.3
}

private func dpadBits(_ c: Control, _ p: CGPoint, _ size: CGSize) -> UInt32 {
    guard case let .dpad(x, y, r0) = c else { return 0 }
    let r = r0 * size.height
    let dx = p.x - x * size.width, dy = p.y - y * size.height
    if hypot(dx, dy) > r * 1.3 { return 0 }
    let dead = r * 0.28
    var bits: UInt32 = 0
    if dy < -dead { bits |= 1 << Btn.up }
    if dy > dead { bits |= 1 << Btn.down }
    if dx < -dead { bits |= 1 << Btn.left }
    if dx > dead { bits |= 1 << Btn.right }
    return bits
}

/// Nearest control under `p` (edit mode).
func controlAt(_ layout: PadLayout, _ p: CGPoint, _ size: CGSize) -> Int? {
    let scored = layout.controls.enumerated().map { i, c in (i, c, hypot(p.x - controlPoint(c, size).x, p.y - controlPoint(c, size).y)) }
    guard let best = scored.min(by: { $0.2 < $1.2 }) else { return nil }
    return best.2 <= best.1.radius * size.height * 1.4 ? best.0 : nil
}

// MARK: - Multitouch

/// UIKit view that reads every finger (SwiftUI gestures only see one).
final class TouchSurface: UIView {
    var layout = menuLayout
    var screenImage: CGSize?
    var onState: (PadState) -> Void = { _ in }
    var onTouch: (CGFloat, CGFloat, Bool) -> Void = { _, _, _ in }
    var touches: PadTouches?

    private var owners: [ObjectIdentifier: Int] = [:]   // touch -> stick axis
    private var stylus: ObjectIdentifier?
    private var active: Set<UITouch> = []
    private let haptic = UIImpactFeedbackGenerator(style: .light)

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        backgroundColor = .clear
    }

    required init?(coder: NSCoder) { fatalError() }

    private var imageRect: CGRect? {
        guard let area = layout.screen, let img = screenImage else { return nil }
        return screenRect(area, img, bounds.size)
    }

    override func touchesBegan(_ set: Set<UITouch>, with event: UIEvent?) {
        let size = bounds.size
        for t in set {
            active.insert(t)
            let p = t.location(in: self)
            if stylus == nil, let r = imageRect, r.contains(p) {
                stylus = ObjectIdentifier(t)
                continue
            }
            for c in layout.controls {
                if case let .stick(axis, _, _, r, _) = c, hypot(p.x - controlPoint(c, size).x, p.y - controlPoint(c, size).y) <= r * size.height * 1.35 {
                    owners[ObjectIdentifier(t)] = axis
                    break
                }
            }
        }
        update(set, ended: false)
    }

    override func touchesMoved(_ set: Set<UITouch>, with event: UIEvent?) { update(set, ended: false) }

    override func touchesEnded(_ set: Set<UITouch>, with event: UIEvent?) {
        update(set, ended: true)
        for t in set {
            active.remove(t)
            owners.removeValue(forKey: ObjectIdentifier(t))
            if stylus == ObjectIdentifier(t) { stylus = nil }
        }
        recompute()
    }

    override func touchesCancelled(_ set: Set<UITouch>, with event: UIEvent?) { touchesEnded(set, with: event) }

    private func update(_ changed: Set<UITouch>, ended: Bool) {
        if let id = stylus, let t = changed.first(where: { ObjectIdentifier($0) == id }), let r = imageRect {
            let p = t.location(in: self)
            onTouch(min(1, max(0, (p.x - r.minX) / r.width)), min(1, max(0, (p.y - r.minY) / r.height)), !ended)
        }
        if !ended { recompute() }
    }

    func reset() {
        active.removeAll()
        owners.removeAll()
        stylus = nil
        recompute()
    }

    private func recompute() {
        let size = bounds.size
        guard size.width > 0 else { return }
        var buttons: UInt32 = 0
        var axes: [Float] = [0, 0, 0, 0]
        var sticks: [Int: CGPoint] = [:]
        var axisHits: Set<Int> = []
        for t in active {
            let id = ObjectIdentifier(t)
            if id == stylus { continue }
            let p = t.location(in: self)
            if let axis = owners[id], let c = layout.controls.first(where: { if case let .stick(a, _, _, _, _) = $0 { return a == axis }; return false }) {
                let center = controlPoint(c, size)
                let radius = c.radius * size.height
                var d = CGPoint(x: (p.x - center.x) / radius, y: (p.y - center.y) / radius)
                let len = hypot(d.x, d.y)
                if len > 1 { d = CGPoint(x: d.x / len, y: d.y / len) }
                axes[axis] = Float(d.x)
                axes[axis + 1] = Float(d.y)
                sticks[axis] = d
                continue
            }
            for (i, c) in layout.controls.enumerated() {
                switch c {
                case let .button(bid, _, _, _, _, _, _, _, axis, value):
                    if hitButton(c, p, size) {
                        if axis >= 0 {
                            axes[axis] = value
                            axisHits.insert(i)
                        } else if bid >= 0 {
                            buttons |= 1 << UInt32(bid)
                        }
                    }
                case .dpad: buttons |= dpadBits(c, p, size)
                case .stick: break
                }
            }
        }
        if let touches {
            if buttons & ~touches.pressed != 0 || !axisHits.subtracting(touches.axisDown).isEmpty { haptic.impactOccurred() }
            if touches.pressed != buttons { touches.pressed = buttons }
            if touches.axisDown != axisHits { touches.axisDown = axisHits }
            if touches.sticks != sticks { touches.sticks = sticks }
        }
        onState(PadState(buttons: buttons, axes: axes))
    }
}

struct TouchLayer: UIViewRepresentable {
    var layout: PadLayout
    var screenImage: CGSize?
    var touches: PadTouches
    var onState: (PadState) -> Void
    var onTouch: (CGFloat, CGFloat, Bool) -> Void

    func makeUIView(context: Context) -> TouchSurface {
        let v = TouchSurface()
        v.touches = touches
        return v
    }

    func updateUIView(_ v: TouchSurface, context: Context) {
        let changed = v.layout != layout
        v.layout = layout
        v.screenImage = screenImage
        v.onState = onState
        v.onTouch = onTouch
        // After this view update: reset() publishes the cleared touches.
        if changed { DispatchQueue.main.async { v.reset() } }
    }
}

// MARK: - Drawing (v1 look, same as PadScreen.kt)

private let padBg = Color(argb: 0xFF07070F)
private let brand = LinearGradient(colors: [Color(argb: 0xFF8833EF), Color(argb: 0xFFF97202)], startPoint: .leading, endPoint: .trailing)

private struct RGB {
    var r: Double, g: Double, b: Double
    init(_ argb: UInt32) {
        r = Double((argb >> 16) & 0xFF) / 255
        g = Double((argb >> 8) & 0xFF) / 255
        b = Double(argb & 0xFF) / 255
    }
    init(r: Double, g: Double, b: Double) { self.r = r; self.g = g; self.b = b }
    var color: Color { Color(.sRGB, red: r, green: g, blue: b, opacity: 1) }
    var luma: Double { r * 0.299 + g * 0.587 + b * 0.114 }
    func lift(_ t: Double) -> RGB { RGB(r: r + (1 - r) * t, g: g + (1 - g) * t, b: b + (1 - b) * t) }
}

/// A button colour as glass: `base` at `alpha`, its rim, its label.
private struct Glass { var base: Color; var alpha: Double; var edge: Color; var text: Color }

private func glass(_ fill: UInt32, _ text: UInt32) -> Glass {
    let c = RGB(fill), t = RGB(text)
    let dark = c.luma < 0.22
    // Neutral (Nintendo) buttons, or coloured symbols on dark (PlayStation).
    if dark && text == 0xFFFFFFFF { return Glass(base: .white, alpha: 0.07, edge: .white.opacity(0.16), text: .white) }
    if dark { return Glass(base: .white, alpha: 0.06, edge: t.color.opacity(0.35), text: t.lift(0.15).color) }
    return Glass(base: c.color, alpha: 0.2, edge: c.color.opacity(0.6), text: c.lift(0.4).color)
}

private func label(_ ctx: inout GraphicsContext, _ text: String, _ at: CGPoint, _ size: CGFloat, _ color: Color) {
    let size = max(6, size)
    ctx.draw(Text(text).font(.system(size: size, weight: .bold)).tracking(text.count > 2 ? size * 0.06 : 0).foregroundColor(color), at: at)
}

private func circle(_ c: CGPoint, _ r: CGFloat) -> Path { Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: 2 * r, height: 2 * r)) }

private func triangle(_ a: CGPoint, _ b: CGPoint, _ c: CGPoint) -> Path {
    var p = Path()
    p.move(to: a)
    p.addLine(to: b)
    p.addLine(to: c)
    p.closeSubpath()
    return p
}

private let symbols: Set<String> = ["✕", "○", "□", "△", "▲", "▼", "◀", "▶"]

/// Console symbols drawn as shapes, exactly centred (a font's glyphs are not).
private func symbol(_ ctx: inout GraphicsContext, _ text: String, _ c: CGPoint, _ size: CGFloat, _ color: Color) {
    let s = size * 0.5
    func pt(_ dx: CGFloat, _ dy: CGFloat) -> CGPoint { CGPoint(x: c.x + dx, y: c.y + dy) }
    var path = Path()
    var filled = false
    switch text {
    case "✕":
        let d = s * 0.78
        path.move(to: pt(-d, -d)); path.addLine(to: pt(d, d))
        path.move(to: pt(d, -d)); path.addLine(to: pt(-d, d))
    case "○":
        path = circle(c, s * 0.85)
    case "□":
        let d = s * 0.74
        path = Path(roundedRect: CGRect(x: c.x - d, y: c.y - d, width: d * 2, height: d * 2), cornerRadius: size * 0.05)
    case "△":
        path = triangle(pt(0, -s * 0.92), pt(s * 0.95, s * 0.7), pt(-s * 0.95, s * 0.7))
    case "▲":
        filled = true; path = triangle(pt(0, -s * 0.7), pt(s * 0.75, s * 0.5), pt(-s * 0.75, s * 0.5))
    case "▼":
        filled = true; path = triangle(pt(0, s * 0.7), pt(s * 0.75, -s * 0.5), pt(-s * 0.75, -s * 0.5))
    case "◀":
        filled = true; path = triangle(pt(-s * 0.7, 0), pt(s * 0.5, -s * 0.75), pt(s * 0.5, s * 0.75))
    case "▶":
        filled = true; path = triangle(pt(s * 0.7, 0), pt(-s * 0.5, -s * 0.75), pt(-s * 0.5, s * 0.75))
    default:
        return
    }
    if filled {
        ctx.fill(path, with: .color(color))
    } else {
        ctx.stroke(path, with: .color(color), style: StrokeStyle(lineWidth: size * 0.11, lineCap: .round, lineJoin: .round))
    }
}

private func buttonLabel(_ ctx: inout GraphicsContext, _ text: String, _ c: CGPoint, _ size: CGFloat, _ color: Color) {
    if symbols.contains(text) { symbol(&ctx, text, c, size, color) } else { label(&ctx, text, c, size, color) }
}

/// The D-pad as one cross (rounded outer corners), so its outline has no inner seams.
private func cross(_ c: CGPoint, _ r: CGFloat, _ arm: CGFloat, _ corner: CGFloat) -> Path {
    let pts: [(CGFloat, CGFloat, Bool)] = [
        (arm, -r, true), (arm, -arm, false), (r, -arm, true), (r, arm, true), (arm, arm, false), (arm, r, true),
        (-arm, r, true), (-arm, arm, false), (-r, arm, true), (-r, -arm, true), (-arm, -arm, false), (-arm, -r, true),
    ]
    var p = Path()
    p.move(to: CGPoint(x: c.x, y: c.y - r))
    for (i, v) in pts.enumerated() {
        let at = CGPoint(x: c.x + v.0, y: c.y + v.1)
        let next = pts[(i + 1) % pts.count]
        if v.2 {
            p.addArc(tangent1End: at, tangent2End: CGPoint(x: c.x + next.0, y: c.y + next.1), radius: corner)
        } else {
            p.addLine(to: at)
        }
    }
    p.closeSubpath()
    return p
}

func drawControls(_ ctx: inout GraphicsContext, _ size: CGSize, _ layout: PadLayout, _ t: PadTouches, _ global: ButtonStyle,
                  _ styles: [Int: ButtonStyle] = [:]) {
    let accent = Color(argb: layout.accent)
    for (i, c) in layout.controls.enumerated() {
        let style = styles[i] ?? global
        let pc = controlPoint(c, size)
        switch c {
        case let .button(id, text, _, _, r0, fill, textColor, pill, axis, _):
            let r = r0 * size.height
            let down = axis >= 0 ? t.axisDown.contains(i) : (id >= 0 && t.pressed & (1 << UInt32(id)) != 0)
            let g: Glass
            switch style {
            case .original:
                g = pill ? Glass(base: .white, alpha: 0.06, edge: .white.opacity(0.16), text: .white.opacity(0.88)) : glass(fill, textColor)
            case .contrast: g = Glass(base: contrastFill, alpha: 1, edge: contrastFill, text: contrastText)
            case .outline: g = Glass(base: .black, alpha: 0.25, edge: .white, text: .white)
            }
            let fillColor: Color
            if !down { fillColor = g.base.opacity(g.alpha) } else if style == .contrast { fillColor = accent } else { fillColor = g.base.opacity(min(1, g.alpha + 0.3)) }
            let fg: Color = down && style == .contrast ? Color.white : g.text
            let edge = down ? accent : g.edge
            let edgeW: CGFloat = style == .outline ? 2 : 1.5
            if pill {
                let shape = Path(roundedRect: CGRect(x: pc.x - r * 2.2, y: pc.y - r * 1.1, width: r * 4.4, height: r * 2.2), cornerRadius: r * 1.1)
                ctx.fill(shape, with: .color(fillColor))
                ctx.stroke(shape, with: .color(edge), lineWidth: down ? 2.5 : edgeW)
                label(&ctx, text, pc, r * 0.62, fg)
            } else {
                // Shadow, then the glass, then its rim.
                ctx.fill(circle(CGPoint(x: pc.x, y: pc.y + r * 0.12), r * 1.04), with: .color(.black.opacity(0.35)))
                ctx.fill(circle(pc, r), with: .color(padBg))
                ctx.fill(circle(pc, r), with: .color(fillColor))
                ctx.stroke(circle(pc, r), with: .color(edge), lineWidth: down ? 3 : edgeW)
                buttonLabel(&ctx, text, pc, r * 0.78, fg)
            }

        case let .dpad(_, _, r0):
            let r = r0 * size.height
            let arm = r * 0.34
            let corner = arm * 0.5
            let base: Color
            switch style {
            case .original: base = .white.opacity(0.065)
            case .contrast: base = contrastFill
            case .outline: base = .black.opacity(0.25)
            }
            let shape = cross(pc, r, arm, corner)
            ctx.fill(shape, with: .color(padBg))
            ctx.fill(shape, with: .color(base))
            if style != .contrast {
                ctx.stroke(shape, with: .color(style == .outline ? Color.white : Color.white.opacity(0.18)), lineWidth: style == .outline ? 2 : 1.3)
            }
            ctx.fill(circle(pc, arm * 0.42), with: .color(.white.opacity(0.05)))
            let hl = accent.opacity(0.55)
            let parts: [(Int, CGRect)] = [
                (Btn.up, CGRect(x: pc.x - arm, y: pc.y - r, width: arm * 2, height: r - arm)),
                (Btn.down, CGRect(x: pc.x - arm, y: pc.y + arm, width: arm * 2, height: r - arm)),
                (Btn.left, CGRect(x: pc.x - r, y: pc.y - arm, width: r - arm, height: arm * 2)),
                (Btn.right, CGRect(x: pc.x + arm, y: pc.y - arm, width: r - arm, height: arm * 2)),
            ]
            for (bit, rect) in parts where t.pressed & (1 << UInt32(bit)) != 0 {
                ctx.fill(Path(roundedRect: rect, cornerRadius: corner), with: .color(hl))
            }
            // Arrows: which way each arm goes.
            let arrow: Color = style == .contrast ? contrastText : Color.white.opacity(0.72)
            let a = arm * 0.42, tip = r * 0.78
            for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] as [(CGFloat, CGFloat)] {
                let p = CGPoint(x: pc.x + dx * tip, y: pc.y + dy * tip)
                let back = CGPoint(x: pc.x + dx * (tip - a * 1.4), y: pc.y + dy * (tip - a * 1.4))
                ctx.fill(triangle(p, CGPoint(x: back.x + dy * a, y: back.y + dx * a), CGPoint(x: back.x - dy * a, y: back.y - dx * a)),
                         with: .color(arrow))
            }

        case let .stick(axis, _, _, r0, tint):
            let r = r0 * size.height
            let value = t.sticks[axis] ?? .zero
            let original = style == .original
            ctx.fill(circle(pc, r), with: .color(.white.opacity(0.04)))
            ctx.stroke(circle(pc, r), with: .color(Color.white.opacity(original ? 0.14 : 0.8)), lineWidth: original ? 1.2 : 2)
            ctx.stroke(circle(pc, r * 0.82), with: .color(.white.opacity(0.025)), lineWidth: r * 0.12)
            let knob = CGPoint(x: pc.x + value.x * r * 0.5, y: pc.y + value.y * r * 0.5)
            let active = value != .zero
            let kr = r * 0.52
            let fill: Color
            switch style {
            case .original: fill = tint == 0xFF3A3A46 ? Color(argb: 0xFF1A1A2B) : Color(argb: tint)
            case .contrast: fill = contrastFill
            case .outline: fill = .black.opacity(0.25)
            }
            ctx.fill(circle(CGPoint(x: knob.x, y: knob.y + kr * 0.15), kr * 1.05), with: .color(.black.opacity(0.45)))
            ctx.fill(circle(knob, kr), with: .color(fill))
            ctx.stroke(circle(knob, kr), with: .color(active ? accent : Color.white.opacity(0.22)), lineWidth: active ? 3 : 1.5)
            ctx.fill(circle(knob, 5), with: .color(accent))
        }
    }
}

// MARK: - Screen

/// Square glass button of the top bar (40 pt target).
private struct ToolButton: View {
    var icon: String
    var label: String
    var tint: Color = .white
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 17, weight: .semibold))
                .foregroundColor(tint)
                .frame(width: 40, height: 40)
                .background(RoundedRectangle(cornerRadius: 12).fill(Color.white.opacity(0.05)))
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.white.opacity(0.12), lineWidth: 1))
        }
        .accessibilityLabel(label)
    }
}

/// Room the notch and the home indicator take (landscape).
private func safeInsets() -> UIEdgeInsets {
    UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.safeAreaInsets ?? .zero
}

struct PadScreen: View {
    @ObservedObject var model: AppModel
    @StateObject private var touches = PadTouches()
    @AppStorage("backdrop") private var backdrop = Backdrop.controller
    @AppStorage("buttonStyle") private var style = ButtonStyle.original
    @State private var editing = false
    @State private var tweaks: [Int: Tweak] = [:]
    @State private var selected: Int?
    @State private var dragStart: Tweak?

    private var base: PadLayout { layoutFor(model.link.game?.platform, screen: model.link.screen != nil) }

    var body: some View {
        GeometryReader { geo in
            // Thumb-anchored placement for this screen (Arrange.swift), inside the safe area.
            let insets = safeInsets()
            let safe = CGRect(x: insets.left, y: 0, width: geo.size.width - insets.left - insets.right,
                              height: geo.size.height - insets.bottom)
            let fit = arrange(base, safe.width, safe.height)
            let arranged = placed(fit, in: safe, of: geo.size)
            let layout = arranged.tweaked(tweaks)
            ZStack {
                padBg.ignoresSafeArea()
                backdropView(geo.size, layout)
                if !editing && layout.screen == nil && safe.height >= 560 { bigTitle(layout, safe.height) }
                Canvas { ctx, size in
                    if let area = layout.screen, let img = model.link.screen {
                        let r = screenRect(area, img, size)
                        ctx.fill(Path(roundedRect: r.insetBy(dx: -4, dy: -4), cornerRadius: 7), with: .color(.black))
                        if let frame = model.link.frame {
                            let c = ctx
                            c.draw(Image(uiImage: frame).interpolation(.none), in: r)
                        }
                    }
                    drawControls(&ctx, size, layout, touches, style, tweaks.compactMapValues { $0.style })
                    if editing, let i = selected, i < layout.controls.count {
                        let c = layout.controls[i]
                        ctx.stroke(circle(CGPoint(x: c.center.x * size.width, y: c.center.y * size.height), c.radius * size.height * 1.2),
                                   with: .color(Color(argb: layout.accent)), style: StrokeStyle(lineWidth: 2, dash: [6, 4]))
                    }
                }
                if editing {
                    editLayer(geo.size, layout)
                } else {
                    TouchLayer(layout: layout, screenImage: model.link.screen, touches: touches,
                               onState: { model.link.sendPad($0) },
                               onTouch: { x, y, down in model.link.sendTouch(x: x, y: y, down: down) })
                }
                topBar(layout, left: insets.left + fit.insetLeft, right: insets.right + fit.insetRight,
                       room: safe.width - fit.insetLeft - fit.insetRight)
                bottomBar(layout, inset: insets.bottom)
            }
        }
        .ignoresSafeArea()
        .statusBarHidden()
        .onAppear { tweaks = TweakStore.load(base) }
        .onChange(of: base.title) { _ in
            tweaks = TweakStore.load(base)
            selected = nil
        }
    }

    @ViewBuilder private func backdropView(_ size: CGSize, _ layout: PadLayout) -> some View {
        if backdrop == .cover, let cover = model.link.game?.cover {
            Image(uiImage: cover).resizable().scaledToFill().frame(width: size.width, height: size.height).clipped()
                .opacity(0.3)
        } else {
            // A soft halo of the console's colour from the top.
            Canvas { ctx, size in
                let r = max(size.width, size.height) * 0.75
                let c = CGPoint(x: size.width / 2, y: -r * 0.35)
                ctx.fill(circle(c, r), with: .radialGradient(Gradient(colors: [Color(argb: layout.accent).opacity(0.16), .clear]),
                                                             center: c, startRadius: 0, endRadius: r))
            }
        }
    }

    /// iPads: the game's name in the free middle.
    private func bigTitle(_ layout: PadLayout, _ height: CGFloat) -> some View {
        VStack(spacing: 8) {
            if model.link.game != nil {
                Text(layout.title.uppercased()).font(.system(size: 12, weight: .bold)).tracking(1.7).foregroundColor(.white.opacity(0.62))
            }
            Text(model.link.game?.name ?? layout.title).font(.system(size: 30, weight: .heavy)).foregroundColor(.white)
                .lineLimit(2).multilineTextAlignment(.center)
            Capsule().fill(brand).frame(width: 48, height: 3).padding(.top, 2)
        }
        .padding(.bottom, height * 0.22)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .allowsHitTesting(false)
    }

    /// "J1 · Mario", "Désactivée · Mario", or nothing.
    private var chip: String? {
        let who = model.link.padOff ? "Désactivée" : (model.link.player > 0 ? "J\(model.link.player)" : nil)
        let parts = [who, model.link.padName.isEmpty ? nil : model.link.padName].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// Between the shoulders; on a narrow screen the title goes first.
    private func topBar(_ layout: PadLayout, left: CGFloat, right: CGFloat, room: CGFloat) -> some View {
        VStack {
            HStack(spacing: 6) {
                if let chip {
                    Text(chip)
                        .font(.system(size: 13, weight: .heavy)).lineLimit(1).foregroundColor(.white)
                        .padding(.horizontal, 14).padding(.vertical, 7)
                        .background(Group {
                            if model.link.padOff { Capsule().fill(Color(argb: 0xFF4A4658)) } else { Capsule().fill(brand) }
                        })
                        .padding(.trailing, 6)
                }
                if room >= 520 {
                    Text(model.link.game?.name ?? layout.title)
                        .font(.system(size: 14, weight: .semibold)).lineLimit(1).foregroundColor(.white.opacity(0.86))
                }
                Spacer(minLength: 0)
                if model.link.game != nil {
                    ToolButton(icon: "xmark", label: "Quitter le jeu", tint: Color(argb: 0xFFFF6B6B)) { model.link.quitGame() }
                }
                ToolButton(icon: backdrop == .controller ? "photo" : "gamecontroller",
                           label: backdrop == .controller ? "Fond : jaquette" : "Fond : manette") {
                    backdrop = backdrop == .controller ? .cover : .controller
                }
                ToolButton(icon: "slider.horizontal.3", label: "Personnaliser", tint: editing ? Color(argb: layout.accent) : Color.white) {
                    editing.toggle()
                    selected = nil
                }
                ToolButton(icon: "wifi.slash", label: "Se déconnecter") { model.link.disconnect() }
            }
            .frame(height: 40)
            .padding(.leading, left)
            .padding(.trailing, right)
            .padding(.top, 12)
            Spacer()
        }
    }

    private func banner(_ text: String, _ color: UInt32) -> some View {
        Text(text).font(.system(size: 13)).foregroundColor(.white).multilineTextAlignment(.center)
            .padding(.horizontal, 12).padding(.vertical, 6)
            .background(RoundedRectangle(cornerRadius: 12).fill(Color(argb: color)))
            .padding(.horizontal, 80)
    }

    /// Warnings, or the Personnaliser tools.
    private func bottomBar(_ layout: PadLayout, inset: CGFloat) -> some View {
        VStack {
            Spacer()
            if editing {
                editTools(layout)
            } else if model.link.padOff {
                banner("Manette désactivée dans AetherPlay (Réglages > Manettes) : les jeux ne la reçoivent pas.", 0xCC3A3648)
            } else if model.link.game != nil && !model.link.wifiInput {
                banner("Les jeux ne reçoivent pas cette manette en Wi-Fi : sur Windows, installe le pilote dans AetherPlay "
                       + "(Réglages > AetherPlay > Manette Android).", 0xCCB3261E)
            }
        }
        .padding(.bottom, max(6, inset))
    }

    private func editTools(_ layout: PadLayout) -> some View {
        HStack(spacing: 14) {
            if let i = selected, i < layout.controls.count {
                // This control only: its own style, then its own colour.
                let t = tweaks[i] ?? Tweak()
                Button("Style : \(t.style?.label ?? "comme les autres")") {
                    let order: [ButtonStyle?] = [nil] + ButtonStyle.allCases
                    var n = t
                    n.style = order[((order.firstIndex(of: t.style) ?? 0) + 1) % order.count]
                    tweaks[i] = n
                    TweakStore.save(base, tweaks)
                }
                if !layout.controls[i].isDpad {
                    Button {
                        var n = t
                        let next = buttonColors[((buttonColors.firstIndex(of: t.color) ?? 0) + 1) % buttonColors.count]
                        n.color = next
                        // A colour shows with the Origine style.
                        if next != nil { n.style = .original }
                        tweaks[i] = n
                        TweakStore.save(base, tweaks)
                    } label: {
                        HStack(spacing: 5) {
                            Text("Couleur")
                            Circle().fill(t.color.map { Color(argb: $0) } ?? .clear)
                                .overlay(Circle().stroke(.white, lineWidth: 1.5)).frame(width: 14, height: 14)
                        }
                    }
                }
            } else {
                Text("Glisse une commande pour la déplacer, pince pour la redimensionner")
                Picker("Style", selection: $style) {
                    ForEach(ButtonStyle.allCases, id: \.self) { Text($0.label).tag($0) }
                }.pickerStyle(.menu)
            }
            Button("Réinitialiser") {
                tweaks = [:]
                selected = nil
                TweakStore.save(base, tweaks)
            }
            Button("Terminé") {
                editing = false
                selected = nil
            }
            .font(.system(size: 14, weight: .bold))
            .foregroundColor(Color(argb: layout.accent))
        }
        .font(.system(size: 13))
        .foregroundColor(.white)
        .tint(.white)
        .padding(.horizontal, 16).padding(.vertical, 8)
        .background(Capsule().fill(Color.black.opacity(0.6)))
    }

    /// Personnaliser: drag a control to move it, pinch to resize it.
    private func editLayer(_ size: CGSize, _ layout: PadLayout) -> some View {
        Color.white.opacity(0.001)
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { g in
                        if dragStart == nil {
                            selected = controlAt(layout, g.startLocation, size)
                            dragStart = selected.map { tweaks[$0] ?? Tweak() }
                        }
                        guard let i = selected, let start = dragStart else { return }
                        var t = start
                        t.dx = start.dx + g.translation.width / size.width
                        t.dy = start.dy + g.translation.height / size.height
                        tweaks[i] = t
                    }
                    .onEnded { _ in
                        dragStart = nil
                        TweakStore.save(base, tweaks)
                    }
            )
            .simultaneousGesture(
                MagnificationGesture()
                    .onChanged { s in
                        guard let i = selected else { return }
                        var t = tweaks[i] ?? Tweak()
                        if dragStart == nil { dragStart = t }
                        t.scale = min(2.2, max(0.5, (dragStart?.scale ?? 1) * s))
                        tweaks[i] = t
                    }
                    .onEnded { _ in
                        dragStart = nil
                        TweakStore.save(base, tweaks)
                    }
            )
    }
}
