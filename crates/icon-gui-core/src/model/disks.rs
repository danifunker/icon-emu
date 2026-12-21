//! Disk images as files: read when attached, written back when the ICON
//! changes them (as a real drive keeps what is written to it).

use icon_core::devices::wd1002::Disk;
use std::path::{Path, PathBuf};

/// An image file and its contents as last written.
#[derive(Debug, Clone)]
pub struct DiskFile {
    pub path: PathBuf,
    pub data: Vec<u8>,
    pub write_protected: bool,
}

impl DiskFile {
    pub fn read(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { path: path.to_path_buf(), data, write_protected: false })
    }

    pub fn diskette(path: &Path) -> Result<(Self, Option<String>), String> {
        let (disk, warning) = icon_core::floppy_image::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((Self { path: path.to_path_buf(), data: disk.data, write_protected: disk.write_protected }, warning))
    }

    /// The file's name, for menus and the status line.
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Replace the contents and write them to the file (through a temporary
    /// file, so a crash never leaves half an image).
    pub fn write(&mut self, data: Vec<u8>) -> Result<(), String> {
        if self.write_protected {
            return Err("This image is write-protected".into());
        }
        write_atomic(&self.path, &data)?;
        self.data = data;
        Ok(())
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if icon_core::floppy_image::archive_path(path) {
        return Err("A2R and IMD are read-only. Choose a raw .img file.".into());
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".icon-tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, data).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// A blank 10 MB (306 x 4 x 17) hard disk.
pub fn blank_hard_disk_10mb() -> Vec<u8> {
    let (c, h, s) = icon_core::devices::wd1002::HD_10MB;
    Disk::blank_hard(c, h, s).data
}

/// A factory-formatted 64 MB drive (Micropolis 1335): what hdformat, fdisk and
/// dinit wrote on the emulated LEXICON, stored sparsely in
/// `disks/hd64-factory.bin` ("ICONHD64", size, then u32 block + 512 bytes per
/// non-zero block; built by scripts/prep-64mb.txt).
pub fn factory_hard_disk_64mb() -> Vec<u8> {
    const SPARSE: &[u8] = include_bytes!("../../../../disks/hd64-factory.bin");
    let size = u32::from_le_bytes(SPARSE[8..12].try_into().unwrap()) as usize;
    let mut data = vec![0u8; size];
    let mut o = 12;
    while o + 516 <= SPARSE.len() {
        let block = u32::from_le_bytes(SPARSE[o..o + 4].try_into().unwrap()) as usize;
        data[block * 512..block * 512 + 512].copy_from_slice(&SPARSE[o + 4..o + 516]);
        o += 516;
    }
    data
}

/// A pre-formatted 640K QNX diskette (empty, as `dinit 2` leaves it).
pub fn blank_floppy_640k() -> Vec<u8> {
    Disk::formatted_floppy_640k()
}

/// A pre-formatted 1.44 MB QNX diskette, as `fdformat 2 +1440k` and `dinit 2`
/// leave it. A release 5.00 fileserver reads it once its hard disk has
/// high-density diskettes turned on (`icon_core::hd_diskettes`).
pub fn blank_floppy_1440k() -> Vec<u8> {
    icon_core::hd_diskettes::blank_diskette(1440).expect("1440 is a known size")
}

#[cfg(test)]
mod tests {
    #[test]
    fn factory_64mb_expands() {
        let d = super::factory_hard_disk_64mb();
        assert!(d.len() > 60 << 20, "{} bytes", d.len());
        assert!(d.iter().any(|&b| b != 0));
    }
}
