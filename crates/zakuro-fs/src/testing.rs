//! lil NCCH and CIA files for tests, shaped like the console's, for the crates that read them

use crate::menu::{darc_read, darc_write, lz11_compress, lz11_decompress};
use crate::romfs_build::{self, BuildFile};

fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    out[at..at + bytes.len()].copy_from_slice(bytes);
}

/// a decrypted NCCH of program_id, its code all text in one page when it has code, and a RomFS of files (DLC only has a RomFS)
pub fn ncch(program_id: u64, code: Option<&[u8]>, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = vec![0; 0x800];
    put(&mut out, 0x100, b"NCCH");
    put(&mut out, 0x118, &program_id.to_le_bytes());
    out[0x18F] = 0x04;
    if let Some(code) = code {
        // the exheader after the header, the ExeFS at 0x600 w/ .code its only file
        put(&mut out, 0x1A0, &3u32.to_le_bytes());
        put(&mut out, 0x210, &[0x0010_0000, 1, code.len() as u32].map(u32::to_le_bytes).concat());
        put(&mut out, 0x400, &program_id.to_le_bytes());
        put(&mut out, 0x600, b".code");
        put(&mut out, 0x60C, &(code.len() as u32).to_le_bytes());
        out.extend_from_slice(code);
    }
    // the RomFS, an IVFC header w/o hashes and level 3 right after
    let files: Vec<_> = files.iter().map(|(path, data)| BuildFile { path: path.to_string(), data: data.to_vec() }).collect();
    let at = out.len().next_multiple_of(0x200);
    out.resize(at + 0x60, 0);
    put(&mut out, at, b"IVFC");
    put(&mut out, at + 0x04, &0x0001_0000u32.to_le_bytes());
    out[at + 0x4C] = 4;
    out.extend(romfs_build::build(&files));
    let size = (out.len() - at).div_ceil(0x200);
    out.resize(at + size * 0x200, 0);
    put(&mut out, 0x1B0, &((at / 0x200) as u32).to_le_bytes());
    put(&mut out, 0x1B4, &(size as u32).to_le_bytes());
    out
}

/// a CIA of title_id at version, w/o certs or a ticket, w/ a content record for each of contents by index, and the bytes of the ones given
pub fn cia(title_id: u64, version: u16, contents: &[(u16, Option<&[u8]>)]) -> Vec<u8> {
    // the TMD's signature, then its header, w/ the records 0x9C4 into it
    let header = 0x2040 + 0x140;
    let tmd_size = 0x140 + 0x9C4 + contents.len() * 0x30;
    let mut out = vec![0; 0x2040 + tmd_size];
    put(&mut out, 0, &0x2020u32.to_le_bytes());
    put(&mut out, 0x10, &(tmd_size as u32).to_le_bytes());
    put(&mut out, 0x2040, &0x0001_0004u32.to_be_bytes());
    put(&mut out, header + 0x4C, &title_id.to_be_bytes());
    put(&mut out, header + 0x9C, &version.to_be_bytes());
    put(&mut out, header + 0x9E, &(contents.len() as u16).to_be_bytes());
    for (i, &(index, data)) in contents.iter().enumerate() {
        let record = header + 0x9C4 + i * 0x30;
        put(&mut out, record, &(0x100 + index as u32).to_be_bytes());
        put(&mut out, record + 0x04, &index.to_be_bytes());
        put(&mut out, record + 0x08, &(data.map_or(0x200, <[u8]>::len) as u64).to_be_bytes());
        if data.is_some() {
            out[0x20 + index as usize / 8] |= 0x80 >> (index % 8);
        }
    }
    for data in contents.iter().filter_map(|&(_, data)| data) {
        out.resize(out.len().next_multiple_of(0x40), 0);
        out.extend_from_slice(data);
    }
    out
}

/// writes data to a file in the temp folder named for test
pub fn write(test: &str, name: &str, data: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("zakuro-{}-{test}-{name}", std::process::id()));
    std::fs::write(&path, data).unwrap();
    path
}

/// a stage as the game has them, with these files in its `TABLES`
pub fn stage(files: &[(&str, &[u8])]) -> Vec<u8> {
    let data = |name: &str, data: &[u8]| if name.starts_with("msg_") { words(data) } else { data.to_vec() };
    let files: Vec<_> = files.iter().map(|(name, bytes)| ((*name).to_owned(), data(name, bytes))).collect();
    lz11_compress(&darc_write("stage", &[("bin.arc".to_owned(), darc_write("bin", &files)), ("mdl.arc".to_owned(), b"models".to_vec())]))
}

/// a sound archive, as far as its name goes
pub fn sound(of: &[u8]) -> Vec<u8> {
    [b"CSAR", of].concat()
}

/// a stage as `stage` makes it, with sounds
pub fn loud_stage(files: &[(&str, &[u8])], sounds: &[u8]) -> Vec<u8> {
    let mut inside: Vec<_> = darc_read(&lz11_decompress(&stage(files)).unwrap()).unwrap().into_iter().map(|(name, data)| (name.replace("stage/", ""), data)).collect();
    inside.push(("sound.snd".to_owned(), sound(sounds)));
    lz11_compress(&darc_write("stage", &inside))
}

/// a cutscene with these characters
pub fn cutscene(script: &[u8], characters: &[(&str, &[u8])]) -> Vec<u8> {
    let characters: Vec<_> = characters.iter().map(|(name, data)| ((*name).to_owned(), data.to_vec())).collect();
    lz11_compress(&darc_write("demo", &[("eff_00.bin".to_owned(), script.to_vec()), ("mdl.arc".to_owned(), darc_write("mdl", &characters))]))
}

/// a message file that says what's in `text`, with Japan's, the USA's and
/// Europe's portrait for it, 1, 2 and 2
pub fn words(text: &[u8]) -> Vec<u8> {
    said(text, [1, 2, 2])
}

pub fn said(text: &[u8], portraits: [u8; 3]) -> Vec<u8> {
    let mut out = b"MsgStdBn\xFF\xFE\0\0\x01\x03\x02\0".to_vec();
    out.resize(0x20, 0);
    let attributes = [&[1, 0, 0, 0, 3, 0, 0, 0], portraits.as_slice()].concat();
    for (magic, data) in [(b"ATR1", attributes.as_slice()), (b"TXT2", text)] {
        out.extend_from_slice(magic);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(16), 0xAB);
    }
    out
}

/// a `0.arc` with these files
pub fn resident(files: &[(&str, &[u8])]) -> Vec<u8> {
    darc_write("resident", &files.iter().map(|(name, data)| ((*name).to_owned(), data.to_vec())).collect::<Vec<_>>())
}
