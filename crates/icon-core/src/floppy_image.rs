//! Native diskette imports. Keep the archive separate from its decoded sectors.
use crate::devices::wd1002::Disk;
use dsk_floppy::imd;
use dsk_flux::flux::{self, a2r};
use std::path::Path;

pub fn archive_path(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("imd") || s.eq_ignore_ascii_case("a2r"))
}

/// Raw images remain writable. The warning describes sectors whose contents
/// couldn't be verified, even if the filesystem itself looks healthy.
pub fn load(path: &Path) -> Result<(Disk, Option<String>), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    decode(path, bytes)
}

fn decode(path: &Path, bytes: Vec<u8>) -> Result<(Disk, Option<String>), String> {
    let (data, geometry, warning) = if a2r::looks_like_a2r(&bytes) {
        let tracks = a2r::parse(&bytes)?;
        let d = flux::decode_disk(&tracks).ok_or("No readable sectors in the A2R capture")?;
        (
            d.image,
            (
                d.cylinders,
                d.heads,
                d.sectors_per_track,
                d.sector_size,
                d.first_record,
            ),
            faults(&d.faults),
        )
    } else if imd::looks_like_imd(&bytes) {
        let d = imd::decode_imd_bytes(&bytes).map_err(|e| e.to_string())?;
        (
            d.image,
            (
                d.cylinders,
                d.heads,
                d.sectors_per_track,
                d.sector_size,
                d.first_record,
            ),
            faults(&d.faults),
        )
    } else if archive_path(path) {
        return Err("Missing A2R or IMD header".into());
    } else {
        return Disk::floppy_from_image(bytes)
            .map(|d| (d, None))
            .ok_or_else(|| "Unrecognised floppy image size".into());
    };
    let mut disk = Disk::floppy_from_image(data).ok_or("Unsupported decoded diskette size")?;
    if geometry
        != (
            disk.cylinders.into(),
            disk.heads.into(),
            disk.sectors.into(),
            512,
            1,
        )
    {
        return Err(format!("Unsupported diskette geometry {geometry:?}"));
    }
    disk.write_protected = true;
    Ok((disk, warning))
}

fn faults<T: std::fmt::Debug>(bad: &[(u32, u32, u32, T)]) -> Option<String> {
    if bad.is_empty() {
        return None;
    }
    let mut msg = format!(
        "{} sector(s) missing or unreliable. Files may be damaged.",
        bad.len()
    );
    for (c, h, s, why) in bad.iter().take(8) {
        msg.push_str(&format!("\nCylinder {c}, side {h}, sector {s} ({why:?})"));
    }
    Some(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_sides_and_interleaved_records() {
        let mut bytes = b"IMD 1.18 test\x1a".to_vec();
        for c in 0..80 {
            for h in 0..2 {
                bytes.extend([5, c, h | 0x40, 8, 2]);
                let ids = [1, 5, 2, 6, 3, 7, 4, 8];
                bytes.extend(ids);
                bytes.extend([0xf0 + h * 2; 8]);
                for r in ids {
                    bytes.extend([if (c, h, r) == (66, 1, 6) { 6 } else { 2 }, h * 10 + r]);
                }
            }
        }
        let (disk, warning) = decode(Path::new("test.IMD"), bytes).unwrap();
        assert!(disk.write_protected);
        assert_eq!(disk.data.len(), 655360);
        assert_eq!(disk.data[512], 2);
        assert_eq!(disk.data[8 * 512], 11);
        assert!(warning.unwrap().contains("66, side 1, sector 6"));

        use crate::devices::wd1002::{Wd1002, ER_ABORT, ST_ERR};
        let mut wd = Wd1002::default();
        wd.drives[3] = Some(disk);
        wd.write(6, 0xb8); // drive 3, side 0
        wd.write(3, 1);
        wd.write(7, 0x30); // write sector
        wd.tick(1000);
        assert_ne!(wd.read(7) & ST_ERR, 0);
        assert_eq!(wd.read(1), ER_ABORT);
        assert!(!wd.drives[3].as_ref().unwrap().dirty);
    }

    #[test]
    fn invalid_archives_are_never_writable_raw_images() {
        for name in ["bad.A2R", "bad.imd"] {
            assert!(decode(Path::new(name), vec![0; 655360]).is_err());
        }
        assert!(
            !decode(Path::new("raw.img"), vec![0; 655360])
                .unwrap()
                .0
                .write_protected
        );
    }
}
