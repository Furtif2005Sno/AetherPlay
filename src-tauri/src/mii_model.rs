//! The Mii 3D model of the user's own Switch firmware: system data
//! 0100000000000802, a "public data" NCA in the emulator's
//! `nand/system/Contents/registered` folder. Its RomFS holds the shapes
//! (`ShapeHigh.dat`) and the face textures (`NXTextureMidSRGB.dat`) the
//! Mii renderer draws with. Decrypted with the user's prod.keys and kept in
//! AetherPlay's cache; nothing of it leaves the computer.

#![allow(dead_code)] // the editor's screen comes next

use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::Aes128;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const MII_MODEL_ID: u64 = 0x0100_0000_0000_0802;
pub const SHAPES: &str = "ShapeHigh.dat";
pub const TEXTURES: &str = "NXTextureMidSRGB.dat";

/// The hex keys of a prod.keys file, by name.
pub fn parse_keys(text: &str) -> HashMap<String, Vec<u8>> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let v = v.trim();
            let bytes = (0..v.len() / 2).map(|i| u8::from_str_radix(v.get(i * 2..i * 2 + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()?;
            Some((k.trim().to_string(), bytes))
        })
        .collect()
}

fn key<'a>(keys: &'a HashMap<String, Vec<u8>>, name: &str, len: usize) -> Result<&'a [u8], String> {
    keys.get(name).filter(|k| k.len() == len).map(|k| k.as_slice()).ok_or_else(|| format!("clé {name} absente de prod.keys"))
}

fn aes(k: &[u8]) -> Aes128 {
    Aes128::new_from_slice(k).expect("16-byte key")
}

fn ecb_dec(k: &[u8], data: &[u8]) -> Vec<u8> {
    let c = aes(k);
    let mut out = data.to_vec();
    for b in out.chunks_exact_mut(16) {
        c.decrypt_block(b.try_into().unwrap());
    }
    out
}

/// AES-XTS decryption of the NCA header, Nintendo's big-endian sector tweak.
fn xts_dec(header_key: &[u8], data: &[u8], first_sector: u128) -> Vec<u8> {
    let (k1, k2) = (aes(&header_key[..16]), aes(&header_key[16..]));
    let mut out = data.to_vec();
    for (s, sector) in out.chunks_exact_mut(0x200).enumerate() {
        let mut t = (first_sector + s as u128).to_be_bytes();
        k2.encrypt_block((&mut t).into());
        let mut t = u128::from_le_bytes(t);
        for b in sector.chunks_exact_mut(16) {
            let tb = t.to_le_bytes();
            for i in 0..16 {
                b[i] ^= tb[i];
            }
            k1.decrypt_block(b.try_into().unwrap());
            for i in 0..16 {
                b[i] ^= tb[i];
            }
            let carry = t >> 127;
            t <<= 1;
            if carry == 1 {
                t ^= 0x87;
            }
        }
    }
    out
}

struct Section {
    file: std::fs::File,
    key: Aes128,
    ctr_hi: [u8; 8],
    start: u64,
}

impl Section {
    /// `size` bytes at `off` from the section start, AES-CTR decrypted.
    fn read(&mut self, off: u64, size: usize) -> Result<Vec<u8>, String> {
        let abs = self.start + off;
        let aligned = abs & !0xF;
        let pad = (abs - aligned) as usize;
        let n = (size + pad + 15) & !0xF;
        let mut buf = vec![0u8; n];
        self.file.seek(SeekFrom::Start(aligned)).map_err(|e| e.to_string())?;
        self.file.read_exact(&mut buf).map_err(|e| e.to_string())?;
        for (i, b) in buf.chunks_exact_mut(16).enumerate() {
            let mut ctr = [0u8; 16];
            ctr[..8].copy_from_slice(&self.ctr_hi);
            ctr[8..].copy_from_slice(&((aligned >> 4) + i as u64).to_be_bytes());
            self.key.encrypt_block((&mut ctr).into());
            for k in 0..16 {
                b[k] ^= ctr[k];
            }
        }
        Ok(buf[pad..pad + size].to_vec())
    }
}

fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// The decrypted header (0xC00) of an NCA, if the keys open it.
fn header(path: &Path, keys: &HashMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = vec![0u8; 0xC00];
    f.read_exact(&mut h).map_err(|e| e.to_string())?;
    let h = xts_dec(key(keys, "header_key", 32)?, &h, 0);
    if &h[0x200..0x204] != b"NCA3" {
        return Err("en-tête NCA illisible".into());
    }
    Ok(h)
}

/// The firmware file holding the Mii model, among `registered`'s NCAs.
pub fn find_archive(registered: &Path, keys: &HashMap<String, Vec<u8>>) -> Option<PathBuf> {
    let mut ncas: Vec<PathBuf> = std::fs::read_dir(registered)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            n.ends_with(".nca") && !n.ends_with(".cnmt.nca")
        })
        .collect();
    ncas.sort();
    ncas.into_iter().find(|p| header(p, keys).is_ok_and(|h| u64le(&h, 0x210) == MII_MODEL_ID && h[0x205] == 5))
}

/// The files of the archive's RomFS whose names are in `wanted`.
pub fn extract(nca: &Path, keys: &HashMap<String, Vec<u8>>, wanted: &[&str]) -> Result<HashMap<String, Vec<u8>>, String> {
    let h = header(nca, keys)?;
    let generation = h[0x206].max(h[0x220]).saturating_sub(1);
    let master = key(keys, &format!("master_key_{generation:02x}"), 16)
        .map_err(|_| format!("clés trop anciennes pour ce firmware (il faut master_key_{generation:02x})"))?;
    let area_source = ["key_area_key_application_source", "key_area_key_ocean_source", "key_area_key_system_source"]
        .get(h[0x207] as usize)
        .ok_or("type de clé inconnu")?;
    let kek = ecb_dec(master, key(keys, "aes_kek_generation_source", 16)?);
    let src = ecb_dec(&kek, key(keys, area_source, 16)?);
    let kak = ecb_dec(&src, key(keys, "aes_key_generation_source", 16)?);
    let area = ecb_dec(&kak, &h[0x300..0x340]);
    let fs = &h[0x400..0x600];
    if fs[4] != 3 || &fs[8..12] != b"IVFC" {
        return Err("archive Mii d'un format inattendu".into());
    }
    let mut ctr_hi = [0u8; 8];
    ctr_hi.copy_from_slice(&fs[0x140..0x148]);
    ctr_hi.reverse();
    let mut sec = Section {
        file: std::fs::File::open(nca).map_err(|e| e.to_string())?,
        key: aes(&area[0x20..0x30]),
        ctr_hi,
        start: u32le(&h, 0x240) as u64 * 0x200,
    };
    // IVFC level 6 (the last) is the RomFS itself.
    let level = 8 + 0x10 + 5 * 0x18;
    let romfs = u64le(fs, level);
    let rh = sec.read(romfs, 0x50)?;
    let (fmt_o, fmt_s, data_o) = (u64le(&rh, 0x38), u64le(&rh, 0x40) as usize, u64le(&rh, 0x48));
    let table = sec.read(romfs + fmt_o, fmt_s)?;
    let mut out = HashMap::new();
    let mut i = 0;
    while i + 0x20 <= table.len() {
        let (off, size, nlen) = (u64le(&table, i + 8), u64le(&table, i + 16) as usize, u32le(&table, i + 0x1C) as usize);
        let name = String::from_utf8_lossy(&table[i + 0x20..(i + 0x20 + nlen).min(table.len())]).to_string();
        if wanted.contains(&name.as_str()) {
            out.insert(name, sec.read(romfs + data_o + off, size)?);
        }
        i += 0x20 + ((nlen + 3) & !3);
    }
    if out.len() != wanted.len() {
        return Err("fichiers du modèle Mii introuvables dans le firmware".into());
    }
    Ok(out)
}

/// The Mii model files in `cache`, extracted from the firmware the first
/// time (and again when the firmware's archive changes).
pub fn load(cache: &Path, registered: &Path, prod_keys: &Path) -> Result<(Vec<u8>, Vec<u8>), String> {
    let keys = parse_keys(&std::fs::read_to_string(prod_keys).map_err(|_| "pas de prod.keys".to_string())?);
    let nca = find_archive(registered, &keys).ok_or("le firmware installé n'a pas le modèle Mii (ou les clés ne l'ouvrent pas)")?;
    let id = nca.file_name().unwrap().to_string_lossy().to_string();
    let marker = cache.join("source.txt");
    if std::fs::read_to_string(&marker).ok().as_deref() != Some(id.as_str()) {
        let files = extract(&nca, &keys, &[SHAPES, TEXTURES])?;
        std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
        for (name, data) in &files {
            std::fs::write(cache.join(name), data).map_err(|e| e.to_string())?;
        }
        std::fs::write(&marker, &id).map_err(|e| e.to_string())?;
    }
    let read = |n: &str| std::fs::read(cache.join(n)).map_err(|e| e.to_string());
    Ok((read(SHAPES)?, read(TEXTURES)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_parsed() {
        let k = parse_keys("header_key = 00112233\nbad = zz\n\nmaster_key_10=FF00\n");
        assert_eq!(k["header_key"], vec![0, 0x11, 0x22, 0x33]);
        assert_eq!(k["master_key_10"], vec![0xFF, 0]);
        assert!(!k.contains_key("bad"));
    }
}
