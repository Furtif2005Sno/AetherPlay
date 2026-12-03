import CoreGraphics

// Responsive placement, same rules as the Android app (android/…/pad/Arrange.kt)
// and the web controller. The layouts are drawn for a phone held sideways
// (fractions of an 844 × 390 pt screen); `arrange` moves each control to the
// same place relative to the thumb it belongs to on the real screen:
// - left / right controls: around a thumb anchor near each side edge, scaled
//   from the short side of the screen (never under a 44 pt target, never
//   giant on an iPad);
// - shoulders: in the top corners;
// - menu buttons (Select / Start / Home): bottom centre when the thumbs leave
//   room, else under the top bar;
// - the second screen (DS, Wii U): as large as fits between the thumbs.
// Control order is kept, so the player's tweaks (by index) still apply on top.

struct Fit {
    var layout: PadLayout
    /// Room taken by the shoulders, for the top bar (pt from each side).
    var insetLeft: CGFloat
    var insetRight: CGFloat
}

private let refW: CGFloat = 844
private let refH: CGFloat = 390
let padTop: CGFloat = 58

private func clamp(_ v: CGFloat, _ lo: CGFloat, _ hi: CGFloat) -> CGFloat { min(max(v, lo), hi) }

private struct Frame {
    let c: CGFloat, side: CGFloat, cy: CGFloat, lx: CGFloat, rx: CGFloat

    init(_ w: CGFloat, _ h: CGFloat) {
        let c = clamp(min(h * 0.46, w * 0.48, w * 0.26), 160, 236)
        let side = clamp(w * 0.03, 20, 40)
        let lo = padTop + c / 2 + 8
        let hi = max(lo, h - c / 2 - 16)
        self.c = c
        self.side = side
        cy = clamp(h - max(h * 0.38, c / 2 + 26), lo, hi)
        lx = side + c / 2
        rx = w - side - c / 2
    }
}

private enum Role { case left, right, shoulder, center }

private extension Control {
    var parts: (x: CGFloat, y: CGFloat, r: CGFloat) {
        switch self {
        case let .button(_, _, x, y, r, _, _, _, _, _): return (x, y, r)
        case let .dpad(x, y, r): return (x, y, r)
        case let .stick(_, x, y, r, _): return (x, y, r)
        }
    }

    var isPill: Bool {
        if case let .button(_, _, _, _, _, _, _, pill, _, _) = self { return pill }
        return false
    }

    var isButton: Bool {
        if case .button = self { return true }
        return false
    }

    func moved(_ x: CGFloat, _ y: CGFloat, _ r: CGFloat) -> Control {
        switch self {
        case let .button(id, label, _, _, _, fill, text, pill, axis, value):
            return .button(id: id, label: label, x: x, y: y, r: r, fill: fill, text: text, pill: pill, axis: axis, axisValue: value)
        case .dpad:
            return .dpad(x: x, y: y, r: r)
        case let .stick(axis, _, _, _, tint):
            return .stick(axis: axis, x: x, y: y, r: r, tint: tint)
        }
    }

    /// Half width / half height when drawn with radius `r`.
    func half(_ r: CGFloat) -> (w: CGFloat, h: CGFloat) { isPill ? (r * 2.2, r * 1.1) : (r, r) }

    var role: Role {
        let p = parts
        if isPill && p.y < 0.16 { return .shoulder }
        if isButton && p.y > 0.8 && p.x > 0.3 && p.x < 0.7 { return .center }
        return p.x < 0.5 ? .left : .right
    }
}

/// `layout` placed on a `w` × `h` pt screen.
func arrange(_ layout: PadLayout, _ w: CGFloat, _ h: CGFloat) -> Fit {
    guard w > 0, h > 0 else { return Fit(layout: layout, insetLeft: 0, insetRight: 0) }
    let ref = Frame(refW, refH)
    let f = Frame(w, h)
    let k = f.c / ref.c
    let shoulderScale = clamp(clamp(w * 0.11, 84, 128) / (refW * 0.11), 0.9, 1.3)

    let n = layout.controls.count
    var xs = [CGFloat](repeating: 0, count: n)
    var ys = [CGFloat](repeating: 0, count: n)
    var rs = [CGFloat](repeating: 0, count: n)
    var innerL = f.lx + f.c / 2
    var innerR = f.rx - f.c / 2
    var insetL = f.side
    var insetR = f.side
    var lowest: CGFloat = 0
    for (i, c) in layout.controls.enumerated() {
        let p = c.parts
        let px = p.x * refW, py = p.y * refH, pr = p.r * refH
        switch c.role {
        case .shoulder:
            let r = pr * shoulderScale
            let hf = c.half(r)
            let x = p.x < 0.5 ? px * shoulderScale : w - (refW - px) * shoulderScale
            xs[i] = x; ys[i] = 12 + hf.h; rs[i] = r
            if p.x < 0.5 { insetL = max(insetL, x + hf.w) } else { insetR = max(insetR, w - x + hf.w) }
        case .left, .right:
            let left = c.role == .left
            // Round buttons: never under a 44 pt target.
            let r = c.isButton && !c.isPill ? max(pr * k, 22) : pr * k
            let hf = c.half(r)
            var x = left ? f.lx + (px - ref.lx) * k : f.rx + (px - ref.rx) * k
            var y = f.cy + (py - ref.cy) * k
            x = left ? clamp(x, hf.w + 8, max(hf.w + 8, w - hf.w - 8)) : clamp(x, min(w - hf.w - 8, hf.w + 8), w - hf.w - 8)
            y = clamp(y, padTop + hf.h * 0.9, max(padTop + hf.h * 0.9, h - hf.h - 10))
            xs[i] = x; ys[i] = y; rs[i] = r
            if left { innerL = max(innerL, x + hf.w) } else { innerR = min(innerR, x - hf.w) }
            lowest = max(lowest, y + hf.h)
        case .center:
            // Round Home button: at least a 44 pt target.
            xs[i] = px; ys[i] = py; rs[i] = c.isButton && !c.isPill ? max(pr, 22) : pr
        }
    }

    // Menu buttons, kept at their phone size and spacing.
    let centre = layout.controls.indices.filter { layout.controls[$0].role == .center }
    var bottomFree = h - 60
    if !centre.isEmpty {
        let ext = centre.map { layout.controls[$0].half(rs[$0]) }
        let minX = zip(centre, ext).map { xs[$0.0] - $0.1.w }.min() ?? 0
        let maxX = zip(centre, ext).map { xs[$0.0] + $0.1.w }.max() ?? 0
        let mid = (minX + maxX) / 2
        let width = maxX - minX
        let screen = layout.screen != nil
        let roomy = innerR - innerL >= width + 48 && !screen
        // Tall screens: room under the thumbs.
        let below = !roomy && !screen && h - 18 - lowest >= (ext.map { $0.h }.max() ?? 0) * 2 + 16
        let cx = roomy ? (innerL + innerR) / 2 : w / 2
        for (j, i) in centre.enumerated() {
            let hh = ext[j].h
            xs[i] = cx + (xs[i] - mid)
            if roomy || below { ys[i] = h - 18 - hh } else if screen { ys[i] = h - 14 - hh } else { ys[i] = padTop + 14 + hh }
            if screen { bottomFree = min(bottomFree, ys[i] - hh - 12) }
        }
    }

    // Second screen between the thumbs.
    var out = layout
    if layout.screen != nil {
        let x0 = innerL + 20
        let x1 = max(x0 + 40, innerR - 20)
        let y0 = padTop + 8
        let y1 = max(y0 + 40, bottomFree)
        out.screen = ScreenArea(x0: x0 / w, y0: y0 / h, x1: x1 / w, y1: y1 / h)
    }
    out.controls = layout.controls.enumerated().map { i, c in c.moved(xs[i] / w, ys[i] / h, rs[i] / h) }
    return Fit(layout: out, insetLeft: insetL + 8, insetRight: insetR + 8)
}

/// `fit` drawn inside a `safe` area of a `size` screen (the notch, the home
/// indicator): fractions of the safe area turned into fractions of the screen.
func placed(_ fit: Fit, in safe: CGRect, of size: CGSize) -> PadLayout {
    guard size.width > 0, size.height > 0 else { return fit.layout }
    let sx = safe.width / size.width, sy = safe.height / size.height
    let ox = safe.minX / size.width, oy = safe.minY / size.height
    var out = fit.layout
    out.controls = out.controls.map { c in
        let p = c.parts
        return c.moved(ox + p.x * sx, oy + p.y * sy, p.r * sy)
    }
    if let a = out.screen {
        out.screen = ScreenArea(x0: ox + a.x0 * sx, y0: oy + a.y0 * sy, x1: ox + a.x1 * sx, y1: oy + a.y1 * sy)
    }
    return out
}
