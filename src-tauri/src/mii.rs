//! Switch Miis: the console's Mii database (`MiiDatabase.dat`, "NFDB") as
//! yuzu-family emulators keep it in system save 8000000000000030, and the
//! 0x44-byte StoreData of one Mii in it.
//!
//! Layout: "NFDB", 100 StoreData slots, version (1), count, CRC16. A
//! StoreData is CoreData (seven little-endian bit-packed words + a 10-char
//! UTF-16 name), a create id (random UUID v4), a CRC of both and a device
//! CRC. The CRCs are CRC16-CCITT (poly 0x1021, start 0) stored big-endian.
//! An emulator that finds a bad database CRC wipes the whole database, so
//! everything written here is checked by reading it back first.

#![allow(dead_code)] // the editor's screen comes next

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_MIIS: usize = 100;
pub const STORE_SIZE: usize = 0x44;
pub const DB_SIZE: usize = 4 + MAX_MIIS * STORE_SIZE + 4;
const NAME_LEN: usize = 10;
/// Device id the emulators use for the device CRC ("Eden Default UID").
const DEVICE_ID: [u8; 16] = *b"Eden Default UID";

/// CRC16-CCITT, start 0, as the Mii library computes it.
fn crc16(data: &[u8]) -> u16 {
    let mut crc: u32 = 0;
    for &b in data {
        crc ^= (b as u32) << 8;
        for _ in 0..8 {
            crc <<= 1;
            if crc & 0x10000 != 0 {
                crc = (crc ^ 0x1021) & 0xFFFF;
            }
        }
    }
    crc as u16
}

/// The device CRC: the device id, then as many zero bits as a StoreData has.
fn device_crc() -> u16 {
    let mut crc: u32 = 0;
    let step = |crc: &mut u32| {
        *crc <<= 1;
        if *crc & 0x10000 != 0 {
            *crc ^= 0x1021;
        }
    };
    for &b in &DEVICE_ID {
        for _ in 0..8 {
            step(&mut crc);
        }
        crc ^= b as u32;
    }
    for _ in 0..STORE_SIZE * 8 {
        step(&mut crc);
    }
    crc as u16
}

/// One table drives the struct, packing, unpacking and range checks:
/// field, word, first bit, width, highest value.
macro_rules! mii_fields {
    ($( $name:ident : $word:literal, $shift:literal, $width:literal, $max:literal; )*) => {
        /// A Mii's features, each the index the console uses (0 ..= max).
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub struct Mii {
            pub name: String,
            /// Random id the console gave the Mii when it was made.
            pub create_id: [u8; 16],
            $( pub $name: u8, )*
        }

        impl Mii {
            /// (field, highest value) of every feature, in the data's order.
            pub const FIELDS: &'static [(&'static str, u8)] = &[ $( (stringify!($name), $max), )* ];

            fn pack(&self) -> [u32; 7] {
                let mut w = [0u32; 7];
                $( w[$word] |= ((self.$name as u32) & ((1u32 << $width) - 1)) << $shift; )*
                w
            }

            fn unpack(w: &[u32; 7], name: String, create_id: [u8; 16]) -> Mii {
                Mii { name, create_id, $( $name: ((w[$word] >> $shift) & ((1u32 << $width) - 1)) as u8, )* }
            }

            /// The first feature out of range, if any.
            pub fn out_of_range(&self) -> Option<&'static str> {
                $( if self.$name > $max { return Some(stringify!($name)); } )*
                None
            }
        }
    };
}

mii_fields! {
    hair_type: 0, 0, 8, 131;
    height: 0, 8, 7, 127;
    mole_type: 0, 15, 1, 1;
    build: 0, 16, 7, 127;
    hair_flip: 0, 23, 1, 1;
    hair_color: 0, 24, 7, 99;
    special: 0, 31, 1, 1;
    eye_color: 1, 0, 7, 99;
    gender: 1, 7, 1, 1;
    eyebrow_color: 1, 8, 7, 99;
    mouth_color: 1, 16, 7, 99;
    beard_color: 1, 24, 7, 99;
    glass_color: 2, 0, 7, 99;
    eye_type: 2, 8, 6, 59;
    region_move: 2, 14, 2, 3;
    mouth_type: 2, 16, 6, 35;
    font_region: 2, 22, 2, 3;
    eye_y: 2, 24, 5, 18;
    glass_scale: 2, 29, 3, 7;
    eyebrow_type: 3, 0, 5, 23;
    mustache_type: 3, 5, 3, 5;
    nose_type: 3, 8, 5, 17;
    beard_type: 3, 13, 3, 5;
    nose_y: 3, 16, 5, 18;
    mouth_aspect: 3, 21, 3, 6;
    mouth_y: 3, 24, 5, 18;
    eyebrow_aspect: 3, 29, 3, 6;
    mustache_y: 4, 0, 5, 16;
    eye_rotate: 4, 5, 3, 7;
    glass_y: 4, 8, 5, 20;
    eye_aspect: 4, 13, 3, 6;
    mole_x: 4, 16, 5, 16;
    eye_scale: 4, 21, 3, 7;
    mole_y: 4, 24, 5, 30;
    glass_type: 5, 0, 5, 19;
    favorite_color: 5, 8, 4, 11;
    faceline_type: 5, 12, 4, 11;
    faceline_color: 5, 16, 4, 9;
    faceline_wrinkle: 5, 20, 4, 11;
    faceline_make: 5, 24, 4, 11;
    eye_x: 5, 28, 4, 12;
    eyebrow_scale: 6, 0, 4, 8;
    eyebrow_rotate: 6, 4, 4, 11;
    eyebrow_x: 6, 8, 4, 12;
    eyebrow_y: 6, 12, 4, 15;
    nose_scale: 6, 16, 4, 8;
    mouth_scale: 6, 20, 4, 8;
    mustache_scale: 6, 24, 4, 8;
    mole_scale: 6, 28, 4, 8;
}

fn new_create_id() -> [u8; 16] {
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).expect("random");
    id[6] = (id[6] & 0x0F) | 0x40; // version 4
    id[8] = (id[8] & 0x3F) | 0x80; // RFC 4122 variant
    id
}

impl Mii {
    /// The console's starting Mii for a new one (as "Créer un Mii › À partir
    /// de zéro" shows it), with a fresh id.
    pub fn new(female: bool, name: &str) -> Mii {
        let mut w = [0u32; 7];
        w[0] = 64 << 8 | 64 << 16 | 1 << 24; // height, build, dark hair
        let mut m = Mii::unpack(&w, name.to_string(), new_create_id());
        m.hair_type = if female { 12 } else { 33 };
        m.gender = female as u8;
        m.eye_type = if female { 4 } else { 2 };
        m.eye_color = 8;
        m.eye_scale = 4;
        m.eye_aspect = 3;
        m.eye_rotate = if female { 3 } else { 4 };
        m.eye_x = 2;
        m.eye_y = 12;
        m.eyebrow_type = if female { 0 } else { 6 };
        m.eyebrow_color = 1;
        m.eyebrow_scale = 4;
        m.eyebrow_aspect = 3;
        m.eyebrow_rotate = 6;
        m.eyebrow_x = 2;
        m.eyebrow_y = 7;
        m.nose_type = 1;
        m.nose_scale = 4;
        m.nose_y = 9;
        m.mouth_type = 23;
        m.mouth_color = 0x13;
        m.mouth_scale = 4;
        m.mouth_aspect = 3;
        m.mouth_y = 13;
        m.beard_color = 8;
        m.mustache_scale = 4;
        m.mustache_y = 10;
        m.glass_color = 8;
        m.glass_scale = 4;
        m.glass_y = 10;
        m.mole_scale = 4;
        m.mole_x = 2;
        m.mole_y = 20;
        m
    }

    /// Why the console would refuse this Mii, if it would.
    pub fn problem(&self) -> Option<String> {
        let units = self.name.encode_utf16().count();
        if units == 0 || units > NAME_LEN || self.name.contains('\0') {
            return Some(format!("le nom doit faire de 1 à {NAME_LEN} caractères"));
        }
        self.out_of_range().map(|f| format!("valeur hors limites : {f}"))
    }

    /// The 0x44 bytes the database holds, checksums included.
    pub fn to_store(&self) -> Result<[u8; STORE_SIZE], String> {
        if let Some(p) = self.problem() {
            return Err(p);
        }
        let mut b = [0u8; STORE_SIZE];
        for (i, w) in self.pack().iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        for (i, u) in self.name.encode_utf16().enumerate() {
            b[0x1C + i * 2..0x1E + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        b[0x30..0x40].copy_from_slice(&self.create_id);
        let crc = crc16(&b[..0x40]);
        b[0x40..0x42].copy_from_slice(&crc.to_be_bytes());
        b[0x42..0x44].copy_from_slice(&device_crc().to_be_bytes());
        Ok(b)
    }

    /// Reads one StoreData; refuses one whose data checksum is wrong. The
    /// device checksum is not checked: it depends on the console that made it.
    pub fn from_store(b: &[u8]) -> Result<Mii, String> {
        if b.len() != STORE_SIZE {
            return Err("taille de Mii invalide".into());
        }
        if crc16(&b[..0x40]).to_be_bytes() != b[0x40..0x42] {
            return Err("somme de contrôle du Mii invalide".into());
        }
        let mut w = [0u32; 7];
        for (i, x) in w.iter_mut().enumerate() {
            *x = u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        }
        let units: Vec<u16> = (0..NAME_LEN)
            .map(|i| u16::from_le_bytes([b[0x1C + i * 2], b[0x1D + i * 2]]))
            .take_while(|&u| u != 0)
            .collect();
        let name = String::from_utf16_lossy(&units);
        let create_id = b[0x30..0x40].try_into().unwrap();
        Ok(Mii::unpack(&w, name, create_id))
    }
}

/// The Miis of a console's database, in its order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Database {
    pub miis: Vec<Mii>,
}

impl Database {
    pub fn parse(b: &[u8]) -> Result<Database, String> {
        if b.len() != DB_SIZE || &b[..4] != b"NFDB" {
            return Err("ce n'est pas une base de Mii Switch".into());
        }
        if crc16(&b[..DB_SIZE - 2]).to_be_bytes() != b[DB_SIZE - 2..] {
            return Err("somme de contrôle de la base de Mii invalide".into());
        }
        let (version, count) = (b[DB_SIZE - 4], b[DB_SIZE - 3] as usize);
        if version != 1 || count >= MAX_MIIS {
            return Err("base de Mii d'une version inconnue".into());
        }
        let miis = (0..count)
            .map(|i| Mii::from_store(&b[4 + i * STORE_SIZE..4 + (i + 1) * STORE_SIZE]))
            .collect::<Result<_, _>>()?;
        Ok(Database { miis })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        // The console treats a full count (100) as broken: 99 at most.
        if self.miis.len() >= MAX_MIIS {
            return Err(format!("{} Mii au plus", MAX_MIIS - 1));
        }
        let mut b = vec![0u8; DB_SIZE];
        b[..4].copy_from_slice(b"NFDB");
        for (i, m) in self.miis.iter().enumerate() {
            b[4 + i * STORE_SIZE..4 + (i + 1) * STORE_SIZE].copy_from_slice(&m.to_store()?);
        }
        b[DB_SIZE - 4] = 1;
        b[DB_SIZE - 3] = self.miis.len() as u8;
        let crc = crc16(&b[..DB_SIZE - 2]);
        b[DB_SIZE - 2..].copy_from_slice(&crc.to_be_bytes());
        Ok(b)
    }
}

/// `MiiDatabase.dat` of a yuzu-family emulator, from its data folder.
pub fn database_path(data_dir: &Path) -> PathBuf {
    data_dir.join("nand/system/save/8000000000000030/MiiDatabase.dat")
}

/// The Miis in that file; none when the emulator has not made it yet.
pub fn load(path: &Path) -> Result<Database, String> {
    match std::fs::read(path) {
        Ok(b) => Database::parse(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Database::default()),
        Err(e) => Err(e.to_string()),
    }
}

/// Writes the database whole, through a temporary file. The file it
/// replaces is kept once as `MiiDatabase.dat.aetherplay-bak`.
pub fn save(path: &Path, db: &Database) -> Result<(), String> {
    let bytes = db.to_bytes()?;
    // Read back what an emulator would read before anything is replaced.
    if Database::parse(&bytes)? != *db {
        return Err("base de Mii incohérente, rien n'a été écrit".into());
    }
    let dir = path.parent().ok_or("dossier introuvable")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let backup = path.with_extension("dat.aetherplay-bak");
    if path.is_file() && !backup.exists() {
        std::fs::copy(path, &backup).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("dat.aetherplay-tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_database_matches_the_emulator() {
        // The file Eden makes on first start: no Mii, CRC 0x60B7.
        let b = Database::default().to_bytes().unwrap();
        assert_eq!(b.len(), 0x1A98);
        assert_eq!(&b[..4], b"NFDB");
        assert_eq!(&b[DB_SIZE - 4..], &[1, 0, 0x60, 0xB7]);
        assert_eq!(Database::parse(&b).unwrap(), Database::default());
    }

    #[test]
    fn mii_round_trips_and_is_checked() {
        let mut m = Mii::new(true, "Élise");
        m.hair_type = 131;
        m.mole_y = 30;
        m.favorite_color = 11;
        let b = m.to_store().unwrap();
        assert_eq!(Mii::from_store(&b).unwrap(), m);
        assert_eq!(m.create_id[6] >> 4, 4);
        let mut bad = b;
        bad[3] ^= 1;
        assert!(Mii::from_store(&bad).is_err());
        m.eye_type = 60;
        assert!(m.to_store().is_err());
        assert!(Mii::new(false, "").to_store().is_err());
        assert!(Mii::new(false, "Onzecaract").to_store().is_ok());
        assert!(Mii::new(false, "Onze-caract").to_store().is_err());
    }

    #[test]
    fn database_saves_with_a_backup() {
        let dir = std::env::temp_dir().join(format!("aetherplay-mii-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = database_path(&dir);
        assert_eq!(load(&path).unwrap(), Database::default());
        save(&path, &Database::default()).unwrap();
        let db = Database { miis: vec![Mii::new(false, "Alex"), Mii::new(true, "Mia")] };
        save(&path, &db).unwrap();
        assert_eq!(load(&path).unwrap(), db);
        let backup = path.with_extension("dat.aetherplay-bak");
        assert_eq!(load(&backup).unwrap(), Database::default());
        let mut full = Database::default();
        full.miis = vec![Mii::new(false, "A"); MAX_MIIS];
        assert!(save(&path, &full).is_err());
        assert_eq!(load(&path).unwrap(), db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod live {
    /// Writes two Miis into the database named by AETHERPLAY_MII_DB, to open
    /// in the emulator's Mii editor (`cargo test --lib mii::live -- --ignored`).
    #[test]
    #[ignore]
    fn write_sample_database() {
        use super::*;
        let path = PathBuf::from(std::env::var("AETHERPLAY_MII_DB").unwrap());
        let mut a = Mii::new(false, "AetherPlay");
        a.hair_type = 50;
        a.hair_color = 4;
        a.favorite_color = 3;
        a.glass_type = 1;
        let mut b = Mii::new(true, "Test Mii");
        b.faceline_color = 3;
        b.favorite_color = 8;
        b.beard_type = 0;
        save(&path, &Database { miis: vec![a, b] }).unwrap();
    }
}
