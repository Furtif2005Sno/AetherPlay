//! Draws a Switch Mii's head with the shapes and textures of the user's
//! firmware (see `mii_model`), in software so it works the same on every
//! platform. Front view, transparent background.
//!
//! Formats: shapes "NFSR" (zlib parts: half-float positions, 10-10-10-2
//! normals, half-float UVs, u16 indices), textures "NFTR" (zlib, Tegra
//! block-linear, BC4 / BC5 / ASTC 4x4). The face (eyes, brows, mouth,
//! mustache, mole) is first drawn into a 64-unit "mask" image that the mask
//! shape then carries, as Nintendo's own Mii library does.

#![allow(dead_code)] // the editor's screen comes next

use crate::mii::Mii;
use std::io::Read;

type Rgb = [f32; 3];

/// nn::mii's 100 common colours (sRGB), indexed by the Mii's colour fields.
const COMMON: [Rgb; 100] = [
    [0.176,0.157,0.157],[0.251,0.125,0.063],[0.361,0.094,0.039],[0.486,0.227,0.078],[0.471,0.471,0.502],
    [0.306,0.243,0.063],[0.533,0.345,0.094],[0.816,0.627,0.290],[0.0,0.0,0.0],[0.424,0.439,0.439],
    [0.4,0.235,0.173],[0.376,0.369,0.188],[0.275,0.329,0.659],[0.220,0.439,0.345],[0.376,0.220,0.063],
    [0.659,0.063,0.031],[0.125,0.188,0.408],[0.659,0.376,0.0],[0.471,0.439,0.408],[0.847,0.322,0.031],
    [0.941,0.047,0.031],[0.961,0.282,0.282],[0.941,0.604,0.455],[0.549,0.314,0.251],[0.518,0.149,0.149],
    [1.0,0.451,0.4],[1.0,0.651,0.651],[1.0,0.753,0.729],[0.451,0.180,0.231],[0.6,0.122,0.239],
    [0.541,0.090,0.243],[0.710,0.243,0.259],[0.780,0.118,0.337],[0.690,0.325,0.506],[0.780,0.329,0.431],
    [0.980,0.459,0.592],[0.988,0.675,0.788],[1.0,0.788,0.847],[0.192,0.110,0.251],[0.216,0.157,0.239],
    [0.298,0.094,0.302],[0.435,0.259,0.702],[0.522,0.361,0.722],[0.753,0.514,0.8],[0.659,0.576,0.788],
    [0.773,0.675,0.902],[0.933,0.745,0.980],[0.824,0.773,0.929],[0.098,0.122,0.251],[0.071,0.247,0.4],
    [0.165,0.510,0.831],[0.341,0.706,0.949],[0.478,0.773,0.871],[0.537,0.651,0.980],[0.518,0.741,0.980],
    [0.631,0.890,1.0],[0.043,0.180,0.212],[0.004,0.239,0.231],[0.051,0.310,0.349],[0.137,0.4,0.388],
    [0.188,0.494,0.549],[0.310,0.682,0.690],[0.478,0.769,0.620],[0.498,0.831,0.753],[0.529,0.898,0.714],
    [0.039,0.290,0.208],[0.263,0.478,0.0],[0.008,0.459,0.384],[0.212,0.6,0.439],[0.294,0.678,0.102],
    [0.573,0.749,0.039],[0.388,0.780,0.533],[0.620,0.878,0.259],[0.588,0.871,0.494],[0.733,0.949,0.667],
    [0.6,0.576,0.169],[0.651,0.584,0.388],[0.8,0.753,0.224],[0.8,0.725,0.529],[0.851,0.8,0.510],
    [0.835,0.851,0.435],[0.835,0.902,0.514],[0.847,0.980,0.616],[0.490,0.271,0.0],[0.902,0.733,0.478],
    [0.996,0.886,0.290],[0.980,0.871,0.510],[0.969,0.918,0.612],[0.980,0.973,0.608],[0.651,0.302,0.118],
    [1.0,0.588,0.051],[0.820,0.608,0.412],[1.0,0.698,0.4],[1.0,0.761,0.549],[0.898,0.812,0.694],
    [0.255,0.255,0.255],[0.608,0.608,0.608],[0.745,0.745,0.745],[0.863,0.843,0.804],[1.0,1.0,1.0],
];
/// Upper-lip colours, by mouth colour.
const LIP: [Rgb; 100] = [
    [0.090,0.078,0.078],[0.125,0.063,0.031],[0.180,0.047,0.020],[0.290,0.137,0.047],[0.329,0.329,0.353],
    [0.153,0.122,0.031],[0.322,0.208,0.055],[0.694,0.502,0.157],[0.0,0.0,0.0],[0.298,0.306,0.306],
    [0.2,0.118,0.086],[0.227,0.220,0.114],[0.165,0.196,0.396],[0.153,0.306,0.243],[0.188,0.110,0.031],
    [0.396,0.039,0.020],[0.063,0.094,0.204],[0.463,0.263,0.0],[0.329,0.306,0.286],[0.510,0.188,0.094],
    [0.471,0.047,0.047],[0.533,0.125,0.157],[0.863,0.471,0.314],[0.275,0.118,0.039],[0.310,0.090,0.090],
    [0.6,0.271,0.239],[0.902,0.522,0.522],[0.902,0.631,0.608],[0.271,0.110,0.137],[0.361,0.075,0.145],
    [0.325,0.055,0.145],[0.427,0.145,0.157],[0.467,0.071,0.204],[0.416,0.196,0.302],[0.467,0.196,0.259],
    [0.686,0.322,0.416],[0.890,0.549,0.675],[0.902,0.671,0.733],[0.098,0.055,0.125],[0.110,0.078,0.122],
    [0.149,0.047,0.153],[0.263,0.157,0.420],[0.314,0.216,0.431],[0.525,0.361,0.561],[0.463,0.404,0.553],
    [0.671,0.565,0.812],[0.831,0.627,0.882],[0.722,0.667,0.835],[0.051,0.063,0.125],[0.035,0.125,0.2],
    [0.114,0.357,0.580],[0.196,0.592,0.855],[0.361,0.678,0.784],[0.404,0.525,0.882],[0.384,0.624,0.882],
    [0.502,0.780,0.902],[0.024,0.090,0.106],[0.004,0.122,0.118],[0.027,0.157,0.176],[0.094,0.278,0.271],
    [0.133,0.345,0.384],[0.188,0.545,0.553],[0.376,0.690,0.529],[0.388,0.749,0.663],[0.412,0.808,0.608],
    [0.020,0.145,0.106],[0.157,0.286,0.0],[0.004,0.275,0.231],[0.149,0.420,0.306],[0.173,0.541,0.0],
    [0.431,0.6,0.0],[0.278,0.702,0.435],[0.510,0.792,0.122],[0.478,0.784,0.376],[0.620,0.855,0.549],
    [0.420,0.404,0.118],[0.455,0.408,0.271],[0.639,0.596,0.086],[0.722,0.639,0.427],[0.765,0.710,0.396],
    [0.749,0.765,0.318],[0.741,0.812,0.392],[0.737,0.882,0.490],[0.294,0.161,0.0],[0.812,0.631,0.353],
    [0.898,0.776,0.133],[0.882,0.765,0.373],[0.871,0.816,0.486],[0.882,0.875,0.478],[0.392,0.180,0.071],
    [0.8,0.471,0.039],[0.737,0.510,0.298],[0.902,0.573,0.251],[0.902,0.643,0.412],[0.808,0.714,0.588],
    [0.129,0.129,0.129],[0.486,0.486,0.486],[0.671,0.671,0.671],[0.776,0.757,0.714],[0.851,0.851,0.851],
];
/// Skin colours, by faceline colour.
const SKIN: [Rgb; 10] = [
    [1.0,0.827,0.678],[1.0,0.714,0.420],[0.871,0.475,0.259],[1.0,0.667,0.549],[0.678,0.318,0.161],
    [0.388,0.173,0.094],[1.0,0.745,0.647],[1.0,0.773,0.561],[0.549,0.235,0.137],[0.235,0.176,0.137],
];
/// Favourite colours (red, orange, yellow, lime, green, blue, sky, pink,
/// purple, brown, white, black).
const FAVORITE: [Rgb; 12] = [
    [0.824,0.118,0.078],[1.0,0.431,0.098],[1.0,0.847,0.125],[0.471,0.824,0.125],[0.0,0.471,0.188],[0.039,0.282,0.706],
    [0.235,0.667,0.871],[0.961,0.353,0.490],[0.451,0.157,0.678],[0.282,0.220,0.094],[0.878,0.878,0.878],[0.094,0.094,0.078],
];

/// The editor's colour choices, as "#rrggbb": common, skin, favourite.
pub fn palette() -> serde_json::Value {
    let hex = |t: &[Rgb]| t.iter().map(|c| format!("#{:02x}{:02x}{:02x}", (c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8)).collect::<Vec<_>>();
    serde_json::json!({ "common": hex(&COMMON), "skin": hex(&SKIN), "favorite": hex(&FAVORITE) })
}
const MOLE: Rgb = [0.071, 0.059, 0.059];
/// Rotation (in 32nds of a turn) at which each eye / eyebrow type is level.
const EYE_LEVEL: [u8; 60] = [3,4,4,4, 3,4,4,4, 3,4,4,4, 4,3,3,4, 4,4,3,3, 4,3,4,3, 3,4,3,4, 4,3,4,4, 4,3,3,3, 4,4,3,3, 3,4,4,3, 3,3,3,3, 3,3,3,3, 4,4,4,4, 3,4,4,3];
const BROW_LEVEL: [u8; 24] = [6,6,5,7, 6,7,6,7, 4,7,6,8, 5,5,6,6, 7,7,6,6, 5,6,7,5];

const SHAPE_GROUPS: [(&str, usize); 12] = [
    ("beard", 4), ("faceline", 12), ("mask", 12), ("hat", 132), ("hatcap", 132), ("forehead", 132),
    ("foreheadcap", 132), ("hair", 132), ("haircap", 132), ("glass", 1), ("nose", 18), ("noseline", 18),
];
const SHAPE_PARTS: usize = 857;
const TEX_GROUPS: [(&str, usize); 11] = [
    ("cap", 132), ("eye", 62), ("eyebrow", 24), ("beard", 2), ("wrinkle", 12), ("makeup", 12),
    ("glass", 20), ("mole", 2), ("mouth", 37), ("mustache", 6), ("noseline", 18),
];

fn u32at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}
fn f32at(d: &[u8], o: usize) -> Option<f32> {
    Some(f32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}
fn half(b: &[u8]) -> f32 {
    let h = u16::from_le_bytes([b[0], b[1]]) as u32;
    let (s, e, m) = (h >> 15, (h >> 10) & 31, h & 1023);
    let v = match e {
        0 => m as f32 / 1024.0 * 2f32.powi(-14),
        31 => 0.0,
        _ => (1.0 + m as f32 / 1024.0) * 2f32.powi(e as i32 - 15),
    };
    if s == 1 { -v } else { v }
}
fn group_index(groups: &[(&str, usize)], group: &str, i: usize) -> Option<usize> {
    let mut base = 0;
    for (g, n) in groups {
        if *g == group {
            return (i < *n).then_some(base + i);
        }
        base += n;
    }
    None
}
/// One zlib part of an archive: (data, its table entry offset).
fn part(d: &[u8], entry: usize) -> Option<Vec<u8>> {
    let (pos, size, comp) = (u32at(d, entry)? as usize, u32at(d, entry + 4)? as usize, u32at(d, entry + 8)? as usize);
    if size == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    flate2::read::ZlibDecoder::new(d.get(pos..pos + comp)?).read_to_end(&mut out).ok()?;
    (out.len() == size).then_some(out)
}

pub struct Tex {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Tex {
    /// Bilinear sample, clamped to the edges.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = (u.clamp(0.0, 1.0) * self.w as f32 - 0.5).clamp(0.0, (self.w - 1) as f32);
        let y = (v.clamp(0.0, 1.0) * self.h as f32 - 0.5).clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: usize, y: usize| self.px[y * self.w + x];
        let mut o = [0.0; 4];
        for k in 0..4 {
            let top = p(x0, y0)[k] * (1.0 - fx) + p(x1, y0)[k] * fx;
            let bottom = p(x0, y1)[k] * (1.0 - fx) + p(x1, y1)[k] * fx;
            o[k] = top * (1.0 - fy) + bottom * fy;
        }
        o
    }
}

/// Tegra block-linear layout to rows, for `wb` x `hb` elements of `bpp` bytes.
fn deswizzle(src: &[u8], wb: usize, hb: usize, bpp: usize) -> Vec<u8> {
    let mut bh = 1;
    while bh < 16 && bh * 8 < hb {
        bh *= 2;
    }
    let gobs_w = (wb * bpp).div_ceil(64);
    let mut out = vec![0u8; wb * hb * bpp];
    for y in 0..hb {
        for x in 0..wb {
            let bx = x * bpp;
            let a = (y / (8 * bh)) * 512 * bh * gobs_w
                + (bx / 64) * 512 * bh
                + ((y % (8 * bh)) / 8) * 512
                + ((bx % 64) / 32) * 256
                + ((y % 8) / 2) * 64
                + ((bx % 32) / 16) * 32
                + (y % 2) * 16
                + (bx % 16);
            let o = (y * wb + x) * bpp;
            if let Some(s) = src.get(a..a + bpp) {
                out[o..o + bpp].copy_from_slice(s);
            }
        }
    }
    out
}

struct Mesh {
    p: Vec<[f32; 3]>,
    n: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    i: Vec<u16>,
}

/// The firmware's Mii shapes and textures.
pub struct Model {
    shapes: Vec<u8>,
    textures: Vec<u8>,
}

impl Model {
    pub fn new(shapes: Vec<u8>, textures: Vec<u8>) -> Result<Model, String> {
        if shapes.get(..4) != Some(b"NFSR") || textures.get(..4) != Some(b"NFTR") {
            return Err("modèle Mii illisible".into());
        }
        Ok(Model { shapes, textures })
    }

    fn texture(&self, group: &str, i: usize) -> Option<Tex> {
        let d = &self.textures;
        let o = 0x64 + group_index(&TEX_GROUPS, group, i)? * 28;
        let raw = part(d, o)?;
        let wh = u32at(d, o + 20)?;
        let (w, h) = ((wh & 0xffff) as usize, (wh >> 16) as usize);
        let fmt = *d.get(o + 24)?;
        let bpp = if fmt == 3 { 8 } else { 16 };
        let lin = deswizzle(&raw, w.div_ceil(4), h.div_ceil(4), bpp);
        let mut px = vec![0u32; w * h];
        match fmt {
            3 => texture2ddecoder::decode_bc4(&lin, w, h, &mut px).ok()?,
            4 => texture2ddecoder::decode_bc5(&lin, w, h, &mut px).ok()?,
            6 => texture2ddecoder::decode_astc(&lin, w, h, 4, 4, &mut px).ok()?,
            _ => return None,
        }
        let px = px
            .iter()
            .map(|p| {
                let b = p.to_le_bytes(); // BGRA
                [b[2] as f32 / 255.0, b[1] as f32 / 255.0, b[0] as f32 / 255.0, b[3] as f32 / 255.0]
            })
            .collect();
        Some(Tex { w, h, px })
    }

    fn shape(&self, group: &str, i: usize) -> Option<Mesh> {
        let d = &self.shapes;
        let o = 0x6c + group_index(&SHAPE_GROUPS, group, i)? * 0x58;
        let raw = part(d, o)?;
        let off: Vec<usize> = (0..5).map(|k| u32at(d, o + 16 + k * 4).unwrap_or(0) as usize).collect();
        let sz: Vec<usize> = (0..5).map(|k| u32at(d, o + 36 + k * 4).unwrap_or(0) as usize).collect();
        let (io, is) = (u32at(d, o + 56)? as usize, u32at(d, o + 60)? as usize);
        let nv = sz[0] / 8;
        if raw.len() < off[0] + nv * 8 || raw.len() < off[1] + nv * 4 || raw.len() < io + is || (sz[2] > 0 && raw.len() < off[2] + nv * 4) {
            return None;
        }
        let p = (0..nv).map(|k| {
            let b = &raw[off[0] + k * 8..];
            [half(b), half(&b[2..]), half(&b[4..])]
        });
        let n = (0..nv).map(|k| {
            let v = u32::from_le_bytes(raw[off[1] + k * 4..off[1] + k * 4 + 4].try_into().unwrap());
            let c = |s: u32| {
                let x = ((v >> s) & 0x3ff) as i32;
                (if x > 511 { x - 1024 } else { x }) as f32 / 511.0
            };
            [c(0), c(10), c(20)]
        });
        let uv = (0..nv).map(|k| {
            if sz[2] == 0 {
                return [0.0, 0.0];
            }
            let b = &raw[off[2] + k * 4..];
            [half(b), half(&b[2..])]
        });
        let i: Vec<u16> = (0..is / 2).map(|k| u16::from_le_bytes([raw[io + k * 2], raw[io + k * 2 + 1]])).collect();
        if i.iter().any(|&x| x as usize >= nv) {
            return None;
        }
        Some(Mesh { p: p.collect(), n: n.collect(), uv: uv.collect(), i })
    }

    /// Where the faceline puts the hair, the nose and the beard.
    fn faceline_points(&self, faceline: usize) -> Option<[[f32; 3]; 3]> {
        let base = 0x6c + SHAPE_PARTS * 0x58 + 132 * 72 + faceline.min(11) * 36;
        let v = |k: usize| -> Option<[f32; 3]> {
            Some([f32at(&self.shapes, base + k * 12)?, f32at(&self.shapes, base + k * 12 + 4)?, f32at(&self.shapes, base + k * 12 + 8)?])
        };
        Some([v(0)?, v(1)?, v(2)?])
    }
}

/// Premultiplied "over".
fn over(dst: &mut [f32; 4], c: [f32; 4]) {
    let a = c[3];
    for k in 0..3 {
        dst[k] = c[k] * a + dst[k] * (1.0 - a);
    }
    dst[3] = a + dst[3] * (1.0 - a);
}

/// Fills triangle (a, b, c) given in pixels, calling `f(x, y, w0, w1, w2)`.
fn raster(w: usize, h: usize, a: [f32; 2], b: [f32; 2], c: [f32; 2], mut f: impl FnMut(usize, usize, f32, f32, f32)) {
    let den = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if den.abs() < 1e-9 {
        return;
    }
    let x0 = a[0].min(b[0]).min(c[0]).max(0.0) as usize;
    let x1 = (a[0].max(b[0]).max(c[0]).max(0.0) as usize + 1).min(w - 1);
    let y0 = a[1].min(b[1]).min(c[1]).max(0.0) as usize;
    let y1 = (a[1].max(b[1]).max(c[1]).max(0.0) as usize + 1).min(h - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let w0 = ((b[1] - c[1]) * (fx - c[0]) + (c[0] - b[0]) * (fy - c[1])) / den;
            let w1 = ((c[1] - a[1]) * (fx - c[0]) + (a[0] - c[0]) * (fy - c[1])) / den;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                f(x, y, w0, w1, w2);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Tint {
    /// Each of R, G, B is a layer of its own colour; alpha from A.
    Layered([Rgb; 3]),
    /// One colour, alpha from R.
    Alpha(Rgb),
}

/// Origin of a face part: where its anchor sits, and whether it is mirrored.
#[derive(Clone, Copy)]
enum Origin {
    Center,
    Left,
    Right,
}

struct FacePart {
    pos: (f32, f32),
    scale: (f32, f32),
    rot: f32,
    origin: Origin,
    tint: Tint,
}

/// Draws one part into the 64-unit mask image (`res` pixels square).
fn draw_face_part(img: &mut [[f32; 4]], res: usize, t: &Tex, p: FacePart) {
    let (add, u01, u23) = match p.origin {
        Origin::Center => (-0.5, 1.0, 0.0),
        Origin::Right => (0.0, 0.0, 1.0),
        Origin::Left => (-1.0, 1.0, 0.0),
    };
    let qx = [1.0 + add, 1.0 + add, add, add];
    let qy = [-0.5, 0.5, 0.5, -0.5];
    let uv = [[u01, 0.0], [u01, 1.0], [u23, 1.0], [u23, 0.0]];
    let (s, c) = p.rot.to_radians().sin_cos();
    let k = res as f32 / 64.0;
    let pts: Vec<[f32; 2]> = (0..4)
        .map(|i| {
            let (x, y) = (qx[i] * p.scale.0, qy[i] * p.scale.1);
            let (x, y) = (x * c - y * s, x * s + y * c);
            [(x * 0.889_614_6 + p.pos.0) * k, (y * 0.927_667_5 + p.pos.1) * k]
        })
        .collect();
    for tri in [[2usize, 1, 3], [1, 3, 0]] {
        raster(res, res, pts[tri[0]], pts[tri[1]], pts[tri[2]], |x, y, w0, w1, w2| {
            let u = w0 * uv[tri[0]][0] + w1 * uv[tri[1]][0] + w2 * uv[tri[2]][0];
            let v = w0 * uv[tri[0]][1] + w1 * uv[tri[1]][1] + w2 * uv[tri[2]][1];
            let t = t.sample(u, v);
            let col = match p.tint {
                Tint::Layered(cs) => {
                    let mut o = [0.0; 4];
                    for k in 0..3 {
                        o[k] = (t[0] * cs[0][k] + t[1] * cs[1][k] + t[2] * cs[2][k]).min(1.0);
                    }
                    o[3] = t[3];
                    o
                }
                Tint::Alpha(c) => [c[0], c[1], c[2], t[0]],
            };
            if col[3] > 0.0 {
                over(&mut img[y * res + x], col);
            }
        });
    }
}

fn color(table: &[Rgb], i: u8) -> Rgb {
    table.get(i as usize).copied().unwrap_or([0.5; 3])
}

/// The face drawn flat: eyes, brows, mouth, mustache, mole.
fn face_mask(model: &Model, m: &Mii, res: usize) -> Tex {
    let mut img = vec![[0.0f32; 4]; res * res];
    let f = |v: u8| v as f32;
    let (x_add, y_add, spacing, x_mul, y_mul) = (3.532_331_2f32, 4.629_278f32, 0.889_614_6f32, 1.779_229_3f32, 1.076_094_3f32);
    if m.mustache_type > 0 {
        if let Some(t) = model.texture("mustache", m.mustache_type as usize) {
            let s = 0.4 * f(m.mustache_scale) + 1.0;
            let y = f(m.mustache_y) * y_mul + y_add + 27.134_275;
            for origin in [Origin::Left, Origin::Right] {
                draw_face_part(&mut img, res, &t, FacePart { pos: (32.0, y), scale: (4.5 * s, 9.0 * s), rot: 0.0, origin, tint: Tint::Alpha(color(&COMMON, m.beard_color)) });
            }
        }
    }
    if let Some(t) = model.texture("mouth", m.mouth_type as usize) {
        let s = 0.4 * f(m.mouth_scale) + 1.0;
        let sy = 0.12 * f(m.mouth_aspect) + 0.64;
        let y = f(m.mouth_y) * y_mul + y_add + 24.629_572;
        let tint = Tint::Layered([color(&COMMON, m.mouth_color), color(&LIP, m.mouth_color), [1.0; 3]]);
        draw_face_part(&mut img, res, &t, FacePart { pos: (32.0, y), scale: (6.1875 * s, 4.5 * s * sy), rot: 0.0, origin: Origin::Center, tint });
    }
    if let Some(t) = model.texture("eyebrow", m.eyebrow_type as usize) {
        let s = 0.4 * f(m.eyebrow_scale) + 1.0;
        let sy = 0.12 * f(m.eyebrow_aspect) + 0.64;
        // The Switch counts eyebrow height from 3 lower than the Wii U.
        let y = (f(m.eyebrow_y) + 3.0) * y_mul + y_add + 11.920_528;
        let level = BROW_LEVEL.get(m.eyebrow_type as usize).copied().unwrap_or(6) as usize;
        let rot = ((m.eyebrow_rotate as usize + 32 - level) % 32) as f32 * 360.0 / 32.0;
        let x = f(m.eyebrow_x) * spacing;
        let tint = Tint::Alpha(color(&COMMON, m.eyebrow_color));
        let scale = (5.0625 * s, 4.5 * s * sy);
        draw_face_part(&mut img, res, &t, FacePart { pos: (32.0 - x, y), scale, rot, origin: Origin::Left, tint });
        draw_face_part(&mut img, res, &t, FacePart { pos: (32.0 + x, y), scale, rot: 360.0 - rot, origin: Origin::Right, tint });
    }
    if let Some(t) = model.texture("eye", m.eye_type as usize) {
        let s = 0.4 * f(m.eye_scale) + 1.0;
        let sy = 0.12 * f(m.eye_aspect) + 0.64;
        let y = f(m.eye_y) * y_mul + y_add + 13.822_246;
        let level = EYE_LEVEL.get(m.eye_type as usize).copied().unwrap_or(4) as usize;
        let rot = ((m.eye_rotate as usize + 32 - level) % 32) as f32 * 360.0 / 32.0;
        let x = f(m.eye_x) * spacing;
        let tint = Tint::Layered([[0.0; 3], [1.0; 3], color(&COMMON, m.eye_color)]);
        let scale = (5.343_75 * s, 4.5 * s * sy);
        draw_face_part(&mut img, res, &t, FacePart { pos: (32.0 - x, y), scale, rot, origin: Origin::Left, tint });
        draw_face_part(&mut img, res, &t, FacePart { pos: (32.0 + x, y), scale, rot: 360.0 - rot, origin: Origin::Right, tint });
    }
    if m.mole_type > 0 {
        if let Some(t) = model.texture("mole", 1) {
            let s = 0.4 * f(m.mole_scale) + 1.0;
            let pos = (f(m.mole_x) * x_mul + x_add + 14.233_834, f(m.mole_y) * y_mul + y_add + 11.178_394 + 2.0 * y_mul);
            draw_face_part(&mut img, res, &t, FacePart { pos, scale: (s, s), rot: 0.0, origin: Origin::Center, tint: Tint::Alpha(MOLE) });
        }
    }
    // Back to straight alpha for sampling.
    for p in img.iter_mut() {
        if p[3] > 0.0 {
            for k in 0..3 {
                p[k] /= p[3];
            }
        }
    }
    Tex { w: res, h: res, px: img }
}

enum Paint<'a> {
    Solid(Rgb),
    /// Texture drawn as is (the face mask).
    Flat(&'a Tex),
    /// Black lines, alpha from R (nose line).
    Line(&'a Tex),
    /// Glasses: colour from R, alpha from G, mirrored across the frame.
    Glass(&'a Tex, Rgb),
    /// Texture lit like a solid (the faceline with make-up, wrinkles…).
    Lit(&'a Tex),
}

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
    z: Vec<f32>,
    /// Turn of the head around its vertical axis: (sin, cos).
    yaw: (f32, f32),
    /// Framing: model units seen from bottom to top, and the lowest one.
    view: (f32, f32),
}

impl Canvas {
    /// Draws `mesh` scaled by `scale`, moved by `off`, mirrored if `flip`.
    fn draw(&mut self, mesh: &Mesh, paint: Paint, off: [f32; 3], scale: [f32; 3], flip: bool) {
        let s = self.h as f32 / self.view.0;
        let bottom = self.view.1;
        let light = {
            let v = [0.3f32, 0.45, 0.85];
            let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            [v[0] / n, v[1] / n, v[2] / n]
        };
        let (w, h) = (self.w, self.h);
        let (sy, cy) = self.yaw;
        // Turned around the head's middle (z = PIVOT).
        const PIVOT: f32 = 10.0;
        let pts: Vec<[f32; 3]> = mesh
            .p
            .iter()
            .map(|p| {
                let x = if flip { -p[0] } else { p[0] };
                let (x, y, z) = (x * scale[0] + off[0], p[1] * scale[1] + off[1], p[2] * scale[2] + off[2] - PIVOT);
                let (x, z) = (x * cy + z * sy, -x * sy + z * cy);
                [x * s + w as f32 / 2.0, h as f32 - (y - bottom) * s, z + PIVOT]
            })
            .collect();
        for t in mesh.i.chunks_exact(3) {
            let (ia, ib, ic) = (t[0] as usize, t[1] as usize, t[2] as usize);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let (px, zb) = (&mut self.px, &mut self.z);
            raster(w, h, [a[0], a[1]], [b[0], b[1]], [c[0], c[1]], |x, y, w0, w1, w2| {
                let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
                let idx = y * w + x;
                if z < zb[idx] - 0.05 {
                    return;
                }
                let lerp2 = |v: &[[f32; 2]]| [w0 * v[ia][0] + w1 * v[ib][0] + w2 * v[ic][0], w0 * v[ia][1] + w1 * v[ib][1] + w2 * v[ic][1]];
                let col: [f32; 4] = match &paint {
                    Paint::Solid(c) => [c[0], c[1], c[2], 1.0],
                    Paint::Flat(t) => {
                        let uv = lerp2(&mesh.uv);
                        t.sample(uv[0], uv[1])
                    }
                    // The faceline's picture is one half, mirrored.
                    Paint::Lit(t) => {
                        let uv = lerp2(&mesh.uv);
                        let m = |v: f32| {
                            let v = v.rem_euclid(2.0);
                            if v > 1.0 { 2.0 - v } else { v }
                        };
                        t.sample(m(uv[0]), m(uv[1]))
                    }
                    Paint::Line(t) => {
                        let uv = lerp2(&mesh.uv);
                        [0.0, 0.0, 0.0, t.sample(uv[0], uv[1])[0]]
                    }
                    Paint::Glass(t, c) => {
                        let uv = lerp2(&mesh.uv);
                        let m = |v: f32| {
                            let v = v.rem_euclid(2.0);
                            if v > 1.0 { 2.0 - v } else { v }
                        };
                        let s = t.sample(m(uv[0]), m(uv[1]));
                        [s[0] * c[0], s[0] * c[1], s[0] * c[2], s[1]]
                    }
                };
                if col[3] <= 0.0 {
                    return;
                }
                if col[3] >= 0.999 {
                    zb[idx] = z;
                }
                let lit = if let Paint::Solid(_) | Paint::Glass(..) | Paint::Lit(_) = paint {
                    let n: Vec<f32> = (0..3)
                        .map(|k| {
                            let v = w0 * mesh.n[ia][k] + w1 * mesh.n[ib][k] + w2 * mesh.n[ic][k];
                            if k == 0 && flip { -v } else { v }
                        })
                        .collect();
                    let n = [n[0] * cy + n[2] * sy, n[1], -n[0] * sy + n[2] * cy];
                    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                    ((n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / len).max(0.0) * 0.55 + 0.55
                } else {
                    1.0
                };
                over(&mut px[idx], [(col[0] * lit).min(1.0), (col[1] * lit).min(1.0), (col[2] * lit).min(1.0), col[3]]);
            });
        }
    }
}

/// The faceline's own picture: the skin, then make-up, wrinkles and the
/// painted beards (types 4 and 5), each over the whole texture. None when
/// there is nothing on the skin.
fn faceline_texture(model: &Model, m: &Mii) -> Option<Tex> {
    let make = (m.faceline_make > 0).then(|| model.texture("makeup", m.faceline_make as usize)).flatten();
    let wrinkle = (m.faceline_wrinkle > 0).then(|| model.texture("wrinkle", m.faceline_wrinkle as usize)).flatten();
    let beard = (m.beard_type >= 4).then(|| model.texture("beard", m.beard_type as usize - 4)).flatten();
    if make.is_none() && wrinkle.is_none() && beard.is_none() {
        return None;
    }
    let skin = color(&SKIN, m.faceline_color);
    let beard_color = color(&COMMON, m.beard_color);
    let (w, h) = (256, 512);
    let mut px = vec![[skin[0], skin[1], skin[2], 1.0]; w * h];
    for (i, p) in px.iter_mut().enumerate() {
        let (u, v) = (((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32);
        if let Some(t) = &make {
            let c = t.sample(u, v);
            over(p, c);
        }
        if let Some(t) = &wrinkle {
            over(p, [0.0, 0.0, 0.0, t.sample(u, v)[0]]);
        }
        if let Some(t) = &beard {
            let a = t.sample(u, v)[0];
            over(p, [beard_color[0], beard_color[1], beard_color[2], a]);
        }
    }
    Some(Tex { w, h, px })
}

/// The Mii's head, front view, `size` x `size` straight-alpha RGBA.
pub fn render(model: &Model, m: &Mii, size: usize) -> Vec<u8> {
    render_turned(model, m, size, 0.0)
}

/// The same, the head turned by `yaw` degrees (positive: to its left).
pub fn render_turned(model: &Model, m: &Mii, size: usize, yaw: f32) -> Vec<u8> {
    render_view(model, m, size, yaw, 0)
}

/// Camera framings, (units seen, lowest unit): the head alone, head and
/// chest, the whole Mii. The head's chin is at 0, its top near 70.
pub const VIEWS: [(f32, f32); 3] = [(100.0, -12.0), (140.0, -60.0), (192.0, -118.0)];

/// A smooth rounded shape (superellipsoid) centred on `c`, half-sizes `r`;
/// `e` < 1 is boxier; `taper` widens it towards the bottom; `tilt` leans it
/// sideways (radians). Made here for the body: no firmware part.
fn blob(c: [f32; 3], r: [f32; 3], e: f32, taper: f32, tilt: f32) -> Mesh {
    use std::f32::consts::PI;
    let (nu, nv) = (28usize, 18usize);
    let sp = |w: f32, k: f32| w.signum() * w.abs().powf(k);
    let (st, ct) = tilt.sin_cos();
    let mut mesh = Mesh { p: Vec::new(), n: Vec::new(), uv: Vec::new(), i: Vec::new() };
    for j in 0..=nv {
        let v = -PI / 2.0 + PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let u = -PI + 2.0 * PI * i as f32 / nu as f32;
            let (x, y, z) = (sp(v.cos(), e) * sp(u.cos(), e), sp(v.sin(), e), sp(v.cos(), e) * sp(u.sin(), e));
            let t = 1.0 - taper * y;
            let (px, py, pz) = (x * r[0] * t, y * r[1], z * r[2] * t);
            let (nx, ny, nz) = (sp(v.cos(), 2.0 - e) * sp(u.cos(), 2.0 - e) / r[0], sp(v.sin(), 2.0 - e) / r[1], sp(v.cos(), 2.0 - e) * sp(u.sin(), 2.0 - e) / r[2]);
            mesh.p.push([c[0] + px * ct - py * st, c[1] + px * st + py * ct, c[2] + pz]);
            mesh.n.push([nx * ct - ny * st, nx * st + ny * ct, nz]);
            mesh.uv.push([0.0, 0.0]);
        }
    }
    let row = nu + 1;
    for j in 0..nv {
        for i in 0..nu {
            let a = (j * row + i) as u16;
            let b = a + 1;
            let c2 = a + row as u16;
            let d = c2 + 1;
            mesh.i.extend_from_slice(&[a, c2, b, b, c2, d]);
        }
    }
    mesh
}

/// The body under the head: our own simple shapes, as tall and as broad as
/// the Mii's height and build say, the top in its favourite colour.
fn draw_body(cv: &mut Canvas, m: &Mii) {
    let bh = 0.8 + 0.45 * m.height as f32 / 127.0;
    let bw = 0.75 + 0.6 * m.build as f32 / 127.0;
    let skin = color(&SKIN, m.faceline_color);
    let top = color(&FAVORITE, m.favorite_color);
    let pants: Rgb = [0.21, 0.23, 0.3];
    let shoes: Rgb = [0.12, 0.12, 0.15];
    let one = [1.0; 3];
    let mut part = |mesh: Mesh, c: Rgb| cv.draw(&mesh, Paint::Solid(c), [0.0; 3], one, false);
    part(blob([0.0, -3.0, 1.0], [6.5, 6.0, 6.5], 1.0, 0.0, 0.0), skin);
    let th = 22.0 * bh;
    let ty = -5.0 - th;
    let tw = 15.0 * bw;
    part(blob([0.0, ty, 2.0], [tw, th, 10.5 * bw], 0.55, 0.18, 0.0), top);
    let hip = ty - th;
    let lh = 18.0 * bh;
    let lx = 6.8 * bw.max(0.9);
    for sx in [-1.0f32, 1.0] {
        part(blob([sx * lx, hip - lh + 5.0, 2.0], [6.4 * bw.max(0.85), lh, 6.8], 0.9, 0.0, 0.0), pants);
        part(blob([sx * lx, hip - 2.0 * lh + 4.0, 5.0], [6.6, 4.2, 9.5], 0.8, 0.0, 0.0), shoes);
        let ah = 17.0 * bh;
        let sh = [sx * (tw + 2.5), -11.0];
        let tilt = sx * 0.14;
        part(blob([sh[0] + sx * ah * tilt.sin().abs(), sh[1] - ah * tilt.cos(), 2.0], [5.0 * bw.max(0.9), ah, 5.2], 0.9, 0.0, tilt), top);
        part(blob([sh[0] + sx * 2.0 * ah * tilt.sin().abs(), sh[1] - 2.0 * ah * tilt.cos() - 1.0, 3.0], [5.4, 5.6, 5.4], 1.0, 0.0, 0.0), skin);
    }
}

/// The Mii seen through camera `cam` (0 head, 1 chest, 2 whole), turned by
/// `yaw` degrees. The head alone (cam 0) has no body, as before.
pub fn render_view(model: &Model, m: &Mii, size: usize, yaw: f32, cam: usize) -> Vec<u8> {
    let ss = 2; // drawn twice as large, then averaged: smooth edges
    let (w, h) = (size * ss, size * ss);
    let yaw = yaw.to_radians().sin_cos();
    let view = VIEWS[cam.min(2)];
    let mut cv = Canvas { w, h, px: vec![[0.0; 4]; w * h], z: vec![f32::MIN; w * h], yaw, view };
    if cam > 0 {
        draw_body(&mut cv, m);
    }
    let fl = m.faceline_type as usize;
    let [hair_at, nose_at, beard_at] = model.faceline_points(fl).unwrap_or([[0.0; 3], [0.0, 24.5, 26.0], [0.0; 3]]);
    let skin = color(&SKIN, m.faceline_color);
    let flip = m.hair_flip == 1;
    let one = [1.0; 3];
    if let Some(s) = model.shape("faceline", fl) {
        match faceline_texture(model, m) {
            Some(t) => cv.draw(&s, Paint::Lit(&t), [0.0; 3], one, false),
            None => cv.draw(&s, Paint::Solid(skin), [0.0; 3], one, false),
        }
    }
    if let Some(s) = model.shape("forehead", m.hair_type as usize) {
        cv.draw(&s, Paint::Solid(skin), hair_at, one, flip);
    }
    if let Some(s) = model.shape("hair", m.hair_type as usize) {
        cv.draw(&s, Paint::Solid(color(&COMMON, m.hair_color)), hair_at, one, flip);
    }
    // Beard types 1-3 have a shape; 4 and 5 are painted on the faceline.
    if (1..4).contains(&m.beard_type) {
        if let Some(s) = model.shape("beard", m.beard_type as usize) {
            cv.draw(&s, Paint::Solid(color(&COMMON, m.beard_color)), beard_at, one, false);
        }
    }
    let ns = 0.175 * m.nose_scale as f32 + 0.4;
    let nose_pos = [nose_at[0], nose_at[1] + (m.nose_y as f32 - 8.0) * -1.5, nose_at[2]];
    if let Some(s) = model.shape("nose", m.nose_type as usize) {
        cv.draw(&s, Paint::Solid(skin), nose_pos, [ns, ns, ns], false);
    }
    let mask = face_mask(model, m, 256);
    if let Some(s) = model.shape("mask", fl) {
        cv.draw(&s, Paint::Flat(&mask), [0.0; 3], one, false);
    }
    if let (Some(s), Some(t)) = (model.shape("noseline", m.nose_type as usize), model.texture("noseline", m.nose_type as usize)) {
        cv.draw(&s, Paint::Line(&t), nose_pos, [ns, ns, ns], false);
    }
    if m.glass_type > 0 {
        if let (Some(s), Some(t)) = (model.shape("glass", 0), model.texture("glass", m.glass_type as usize)) {
            let gs = 0.175 * m.glass_scale as f32 + 0.4;
            let pos = [0.0, nose_at[1] + (m.glass_y as f32 - 11.0) * -1.5 + 5.0, nose_at[2] + 2.0];
            cv.draw(&s, Paint::Glass(&t, color(&COMMON, m.glass_color)), pos, [gs, gs, gs], false);
        }
    }
    // Average each ss x ss block, back to straight alpha.
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f32; 4];
            for dy in 0..ss {
                for dx in 0..ss {
                    let p = cv.px[(y * ss + dy) * w + x * ss + dx];
                    for k in 0..4 {
                        acc[k] += p[k];
                    }
                }
            }
            let n = (ss * ss) as f32;
            let a = acc[3] / n;
            for k in 0..3 {
                let v = if a > 0.0 { acc[k] / n / a } else { 0.0 };
                out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            out.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    out
}

/// The same, as a PNG file's bytes.
pub fn render_png(model: &Model, m: &Mii, size: usize, yaw: f32, cam: usize) -> Result<Vec<u8>, String> {
    let rgba = render_view(model, m, size, yaw, cam);
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, size as u32, size as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_linear_layout() {
        // 8 x 16 elements of 2 bytes, each holding its own address / 2.
        let src: Vec<u8> = (0..1024u16).flat_map(|i| i.to_le_bytes()).collect();
        let out = deswizzle(&src, 8, 16, 2);
        let at = |x: usize, y: usize| u16::from_le_bytes([out[(y * 8 + x) * 2], out[(y * 8 + x) * 2 + 1]]);
        assert_eq!(at(0, 0), 0);
        assert_eq!(at(1, 0), 1);
        assert_eq!(at(0, 1), 8); // second row of a 16-byte line: +16 bytes
        assert_eq!(at(0, 2), 32); // +64 bytes
        assert_eq!(at(0, 8), 256); // next GOB down: +512 bytes
    }

    #[test]
    fn half_floats() {
        assert_eq!(half(&0x3C00u16.to_le_bytes()), 1.0);
        assert_eq!(half(&0xC000u16.to_le_bytes()), -2.0);
        assert_eq!(half(&0x3800u16.to_le_bytes()), 0.5);
    }

    #[test]
    fn bad_model_is_refused() {
        assert!(Model::new(vec![0; 8], vec![0; 8]).is_err());
    }

    /// Renders three Miis from the emulator's firmware into the folder named
    /// by AETHERPLAY_MII_OUT (`cargo test --lib mii_render -- --ignored`).
    #[test]
    #[ignore]
    fn render_from_firmware() {
        let out = std::path::PathBuf::from(std::env::var("AETHERPLAY_MII_OUT").unwrap());
        let data = std::path::PathBuf::from(std::env::var("APPDATA").unwrap()).join("eden");
        let (shapes, textures) = crate::mii_model::load(&out.join("cache"), &data.join("nand/system/Contents/registered"), &data.join("keys/prod.keys")).unwrap();
        let model = Model::new(shapes, textures).unwrap();
        let mut a = Mii::new(false, "AetherPlay");
        a.hair_type = 50;
        a.hair_color = 4;
        a.glass_type = 1;
        let mut b = Mii::new(true, "Test Mii");
        b.faceline_color = 3;
        let mut c = Mii::new(false, "Barbu");
        c.faceline_type = 3;
        c.faceline_color = 4;
        c.hair_type = 70;
        c.hair_color = 0;
        c.beard_type = 2;
        c.beard_color = 0;
        c.mustache_type = 2;
        c.mole_type = 1;
        c.eye_type = 20;
        c.eye_color = 12;
        c.mouth_type = 5;
        c.eyebrow_type = 10;
        c.hair_flip = 1;
        let mut d = Mii::new(false, "Peint");
        d.faceline_make = 3;
        d.faceline_wrinkle = 4;
        d.beard_type = 4;
        d.beard_color = 1;
        let mut e = Mii::new(true, "Maquillage");
        e.faceline_make = 9;
        e.faceline_wrinkle = 2;
        for (name, m, yaw) in [("aetherplay", &a, 0.0), ("test", &b, 0.0), ("barbu", &c, 0.0), ("peint", &d, 0.0), ("maquillage", &e, 0.0),
            ("barbu-30", &c, 30.0), ("aetherplay-60", &a, -60.0), ("peint-90", &d, 90.0)]
        {
            std::fs::write(out.join(format!("{name}.png")), render_png(&model, m, 256, yaw, 0).unwrap()).unwrap();
        }
        let mut big = a.clone();
        big.height = 127;
        big.build = 120;
        let mut small = b.clone();
        small.height = 0;
        small.build = 10;
        for (name, m, yaw, cam) in [("corps", &a, 0.0, 2), ("corps-grand", &big, 0.0, 2), ("corps-petit", &small, 0.0, 2), ("buste", &c, 0.0, 1), ("corps-30", &d, 30.0, 2), ("corps-90", &e, 90.0, 2)] {
            std::fs::write(out.join(format!("{name}.png")), render_png(&model, m, 384, yaw, cam).unwrap()).unwrap();
        }
    }
}
