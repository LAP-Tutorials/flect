#![cfg_attr(not(windows), allow(dead_code))]

use std::{
    collections::HashMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const SWITCH: &str = "--flect-update-helper";
const EXE: &str = "flect-preview.exe";
const MAX_FILES: usize = 4096;
const MAX_BYTES: u64 = 512 * 1024 * 1024;

fn invalid(detail: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail)
}

fn stable_version(input: &str) -> io::Result<semver::Version> {
    let v = semver::Version::parse(input).map_err(|_| invalid("Invalid update version."))?;
    if !v.pre.is_empty() || !v.build.is_empty() {
        return Err(invalid("Update version must be a plain stable version."));
    }
    Ok(v)
}

#[cfg(windows)]
pub fn queue(root: &Path, asset_path: &Path, version: &str, installed: bool) -> io::Result<()> {
    use std::{
        env,
        os::windows::process::CommandExt,
        process::{self, Command, Stdio},
    };

    let version = stable_version(version)?.to_string();
    // Keep a normal Windows path for msiexec and any later child process;
    // canonicalize() can produce an extended-length prefix MSI rejects.
    let root = std::path::absolute(root)?;
    let job = env::temp_dir().join(format!("Flect-update-{}", Uuid::new_v4()));
    fs::create_dir(&job)?;
    let exe = job.join("flect-updater.exe");
    let asset = job.join(if installed {
        "update.msi"
    } else {
        "update.zip"
    });
    let result = (|| -> io::Result<()> {
        fs::copy(env::current_exe()?, &exe)?;
        fs::copy(asset_path, &asset)?;
        let log = File::create(job.join("update.log"))?;
        let err = log.try_clone()?;
        Command::new(&exe)
            .arg(SWITCH)
            .arg(process::id().to_string())
            .arg(&root)
            .arg(&version)
            .arg(if installed { "msi" } else { "zip" })
            .current_dir(&job)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(err))
            .creation_flags(0x0000_0008 | 0x0000_0200) // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
            .spawn()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&job);
    }
    result
}

#[cfg(not(windows))]
pub fn queue(_: &Path, _: &Path, _: &str, _: bool) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Windows only."))
}

#[cfg(windows)]
fn wait_for_exit(pid: u32) -> io::Result<()> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, WAIT_FAILED, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, WaitForSingleObject},
    };

    // SYNCHRONIZE only: the helper never terminates a process.
    let handle = unsafe { OpenProcess(0x0010_0000, 0, pid) };
    if handle.is_null() {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            return Ok(()); // Process already exited.
        }
        return Err(error);
    }
    let result = unsafe { WaitForSingleObject(handle, 45_000) };
    let wait_error = (result == WAIT_FAILED).then(io::Error::last_os_error);
    unsafe { CloseHandle(handle) };
    if result == WAIT_OBJECT_0 {
        Ok(())
    } else if let Some(error) = wait_error {
        Err(error)
    } else {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Flect did not close in time.",
        ))
    }
}

#[cfg(windows)]
fn msiexec() -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buffer = [0_u16; 1024];
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..len])).join("msiexec.exe"))
}

#[cfg(windows)]
fn apply(args: &[OsString]) -> io::Result<()> {
    use std::{
        env,
        process::{Command, Stdio},
    };

    let [pid, root, version, kind] = args else {
        return Err(invalid("Invalid helper arguments."));
    };
    let pid: u32 = pid
        .to_str()
        .and_then(|s| s.parse().ok())
        .filter(|p| *p != 0)
        .ok_or_else(|| invalid("Invalid Flect process ID."))?;
    let root = PathBuf::from(root);
    let version = stable_version(
        version
            .to_str()
            .ok_or_else(|| invalid("Invalid version."))?,
    )?;
    let job_exe = env::current_exe()?;
    let job = job_exe
        .parent()
        .ok_or_else(|| invalid("Invalid helper directory."))?;
    if !root.is_absolute()
        || !root.join(EXE).is_file()
        || !job
            .file_name()
            .and_then(|x| x.to_str())
            .and_then(|n| n.strip_prefix("Flect-update-"))
            .is_some_and(|id| Uuid::parse_str(id).is_ok())
    {
        return Err(invalid("Invalid update location."));
    }
    wait_for_exit(pid)?;
    let target = match kind.to_str() {
        Some("msi") => {
            if !root.join("installed-preview.flag").is_file() {
                return Err(invalid("The current Flect is not an MSI installation."));
            }
            let msi = job.join("update.msi");
            if !msi.is_file() {
                return Err(invalid("Missing Windows installer."));
            }
            let status = Command::new(msiexec()?)
                .arg("/i")
                .arg(msi)
                .args(["/passive", "/norestart", "/L*v"])
                .arg(job.join("msi.log"))
                .status()?;
            match status.code() {
                Some(0) => println!("MSI {version} installed successfully."),
                Some(3010) => {
                    println!("MSI {version} is installed. Restart Windows to finish. No restart was started.");
                    return Ok(());
                }
                _ => {
                    return Err(io::Error::other(format!(
                        "Windows Installer failed: {status}."
                    )))
                }
            }
            root
        }
        Some("zip") => install_portable(&root, &job.join("update.zip"), &version)?,
        _ => return Err(invalid("Unknown update package type.")),
    };
    let payload = if kind == "msi" {
        "update.msi"
    } else {
        "update.zip"
    };
    let _ = fs::remove_file(job.join(payload));
    Command::new(target.join(EXE))
        .current_dir(&target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    println!("Started Flect {version} from {}", target.display());
    Ok(())
}

pub fn run_helper(args: &[OsString]) -> Option<i32> {
    if args.first().is_none_or(|x| x != SWITCH) {
        return None;
    }
    #[cfg(windows)]
    return Some(match apply(&args[1..]) {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(io::stderr(), "Flect update failed: {error}");
            1
        }
    });
    #[cfg(not(windows))]
    Some(1)
}

fn reserved(part: &str) -> bool {
    let upper = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit())
}

fn safe_parts(name: &str, directory: bool) -> io::Result<Vec<&str>> {
    // Current release paths are ASCII. Reject exotic Unicode aliases, Windows
    // drive/stream separators, UNC/absolute names and device paths at once.
    let name = if directory {
        name.strip_suffix('/').unwrap_or(name)
    } else {
        name
    };
    if name.len() > 240 {
        return Err(invalid("ZIP path is too long."));
    }
    let parts = name.split('/').collect::<Vec<_>>();
    if parts.iter().any(|p| {
        p.is_empty()
            || p.ends_with(['.', ' '])
            || reserved(p)
            || !p
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" _.-".contains(&b))
    }) {
        return Err(invalid("Unsafe ZIP entry path."));
    }
    Ok(parts)
}

// Directory records are optional. Remember each component spelling and type
// so conflicting paths cannot alias on case-insensitive Windows filesystems.
fn reserve_paths(
    targets: &mut HashMap<String, (String, bool, bool)>,
    parts: &[&str],
    directory: bool,
) -> io::Result<()> {
    for i in 1..=parts.len() {
        let spelling = parts[..i].join("/");
        let key = spelling.to_ascii_lowercase();
        let final_part = i == parts.len();
        let is_directory = !final_part || directory;
        match targets.entry(key) {
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert((spelling, is_directory, final_part));
            }
            std::collections::hash_map::Entry::Occupied(mut o) => {
                let existing = o.get_mut();
                if existing.0 != spelling
                    || existing.1 != is_directory
                    || (final_part && existing.2)
                {
                    return Err(invalid("Duplicate or conflicting ZIP entry path."));
                }
                existing.2 |= final_part;
            }
        }
    }
    Ok(())
}

// zip indexes entries by name, so exact duplicate records can disappear
// before by_index() is called. Count the raw directory records first.
fn validate_central_directory(reader: &mut File, start: u64, entries: usize) -> io::Result<()> {
    let mut at = start;
    let mut seen = 0;
    loop {
        reader.seek(SeekFrom::Start(at))?;
        let mut signature = [0_u8; 4];
        reader.read_exact(&mut signature)?;
        if &signature == b"PK\x05\x06" || &signature == b"PK\x06\x06" {
            break;
        }
        if &signature != b"PK\x01\x02" || seen >= entries || seen >= MAX_FILES {
            return Err(invalid("Unexpected or duplicate ZIP directory entry."));
        }
        let mut rest = [0_u8; 42];
        reader.read_exact(&mut rest)?;
        let size = |i| u16::from_le_bytes([rest[i], rest[i + 1]]) as u64;
        // File-name, additional data, and entry-comment lengths.
        at = at
            .checked_add(46 + size(24) + size(26) + size(28))
            .ok_or_else(|| invalid("Invalid ZIP directory size."))?;
        seen += 1;
    }
    if seen != entries {
        return Err(invalid(
            "ZIP directory entry count disagrees with its header.",
        ));
    }
    Ok(())
}

fn extract(asset: &Path, dest: &Path) -> io::Result<()> {
    let archive_file = File::open(asset)?;
    let mut header_reader = File::open(asset)?;
    let mut archive = zip::ZipArchive::new(archive_file)?;
    if archive.is_empty() || archive.len() > MAX_FILES {
        return Err(invalid("Invalid ZIP entry count."));
    }

    validate_central_directory(
        &mut header_reader,
        archive.central_directory_start(),
        archive.len(),
    )?;
    let mut targets = HashMap::new();
    let mut total = 0_u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let directory = entry.is_dir();
        let parts = safe_parts(entry.name(), directory)?;
        reserve_paths(&mut targets, &parts, directory)?;
        if entry.is_symlink()
            || entry.unix_mode().is_some_and(|mode| {
                let kind = mode & 0o170000;
                kind != 0 && kind != if directory { 0o040000 } else { 0o100000 }
            })
        {
            return Err(invalid("ZIP links and special files are not allowed."));
        }
        // Central-file-header external attributes include Windows flags in
        // the low word. We never recreate filesystem attributes, but reject
        // explicitly advertised reparse points too.
        let external_offset = entry
            .central_header_start()
            .checked_add(38)
            .ok_or_else(|| invalid("Invalid ZIP entry attributes."))?;
        header_reader.seek(SeekFrom::Start(external_offset))?;
        let mut attrs = [0_u8; 4];
        header_reader.read_exact(&mut attrs)?;
        if u32::from_le_bytes(attrs) & 0x400 != 0 {
            return Err(invalid("ZIP reparse points are not allowed."));
        }
        let size = entry.size();
        total = total
            .checked_add(size)
            .filter(|bytes| *bytes <= MAX_BYTES)
            .ok_or_else(|| invalid("Unpacked update is too large."))?;
        let output = parts
            .iter()
            .fold(dest.to_path_buf(), |p, part| p.join(part));
        if directory {
            if size != 0 {
                return Err(invalid("ZIP directory contains data."));
            }
            fs::create_dir_all(&output)?;
        } else {
            fs::create_dir_all(
                output
                    .parent()
                    .ok_or_else(|| invalid("Invalid entry path."))?,
            )?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&output)?;
            let actual = io::copy(&mut entry.by_ref().take(size + 1), &mut file)?;
            if actual != size {
                return Err(invalid("ZIP entry length disagrees with its header."));
            }
            file.flush()?;
        }
    }
    Ok(())
}

fn install_portable(root: &Path, asset: &Path, version: &semver::Version) -> io::Result<PathBuf> {
    let parent = root
        .parent()
        .ok_or_else(|| invalid("No sibling folder is available."))?;
    let id = Uuid::new_v4();
    let staging = parent.join(format!(".Flect-staging-{id}"));
    let target = parent.join(format!("Flect Preview {version}-{id}"));
    fs::create_dir(&staging)?;
    let result = (|| {
        extract(asset, &staging)?;
        for path in [
            EXE,
            "public/index.html",
            "public/app.js",
            "public/style.css",
            "scrcpy-runtime/scrcpy.exe",
            "scrcpy-runtime/adb.exe",
        ] {
            if !fs::metadata(staging.join(path)).is_ok_and(|m| m.is_file() && m.len() != 0) {
                return Err(invalid("Incomplete Flect portable release."));
            }
        }
        if target.exists() {
            return Err(invalid("Portable update folder already exists."));
        }
        fs::rename(&staging, &target)?;
        Ok(target)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_windows_path_aliases() {
        for name in [
            "../x", "./x", "/x", "C:/x", "a:stream", "a\\b", "file.", "name ", "CON.txt", "COM1",
            "a//b",
        ] {
            assert!(safe_parts(name, false).is_err(), "{name}");
        }
        let mut targets = HashMap::new();
        assert!(reserve_paths(&mut targets, &["public", "index.html"], false).is_ok());
        assert!(reserve_paths(&mut targets, &["public"], true).is_ok());
        assert!(reserve_paths(&mut targets, &["PUBLIC", "other.html"], false).is_err());
        assert!(reserve_paths(&mut targets, &["public", "INDEX.html"], false).is_err());
        assert!(reserve_paths(&mut targets, &["public", "index.html"], false).is_err());
    }

    #[test]
    fn raw_central_records_expose_duplicates_and_reparse_points() -> io::Result<()> {
        let base = std::env::temp_dir().join(format!("flect-zip-test-{}", Uuid::new_v4()));
        fs::create_dir(&base)?;
        let result = (|| -> io::Result<()> {
            let asset = base.join("test.zip");
            let out = base.join("out");
            fs::create_dir(&out)?;
            let mut zip = zip::ZipWriter::new(File::create(&asset)?);
            for name in ["aa", "bb"] {
                zip.start_file(name, zip::write::SimpleFileOptions::default())?;
                zip.write_all(b"fixture")?;
            }
            zip.finish()?;
            let mut bytes = fs::read(&asset)?;
            let central =
                zip::ZipArchive::new(File::open(&asset)?)?.central_directory_start() as usize;
            let second = central + 46 + 2;
            // Mark the first entry as a Windows reparse point.
            bytes[central + 39] |= 4;
            fs::write(&asset, &bytes)?;
            assert!(extract(&asset, &out).is_err());
            bytes[central + 39] &= !4;
            // Patch both local and directory names for record two. The
            // archive reader may otherwise index only one entry named aa.
            let local =
                u32::from_le_bytes(bytes[second + 42..second + 46].try_into().unwrap()) as usize;
            bytes[local + 30..local + 32].copy_from_slice(b"aa");
            bytes[second + 46..second + 48].copy_from_slice(b"aa");
            fs::write(&asset, &bytes)?;
            assert!(extract(&asset, &out).is_err());
            assert_eq!(fs::read_dir(&out)?.count(), 0);
            Ok(())
        })();
        let _ = fs::remove_dir_all(&base);
        result
    }

    #[test]
    fn portable_install_keeps_original_and_rejects_incomplete_archives() -> io::Result<()> {
        let base = std::env::temp_dir().join(format!("flect-test-{}", Uuid::new_v4()));
        let root = base.join("original");
        fs::create_dir_all(&root)?;
        let result = (|| -> io::Result<()> {
            fs::write(root.join("user-data"), b"keep me")?;
            let asset = base.join("portable.zip");
            let mut zip = zip::ZipWriter::new(File::create(&asset)?);
            for path in [
                EXE,
                "public/index.html",
                "public/app.js",
                "public/style.css",
                "scrcpy-runtime/scrcpy.exe",
                "scrcpy-runtime/adb.exe",
            ] {
                zip.start_file(path, zip::write::SimpleFileOptions::default())?;
                zip.write_all(b"fixture")?;
            }
            zip.finish()?;
            let version = semver::Version::new(1, 2, 3);
            let target = install_portable(&root, &asset, &version)?;
            assert_ne!(target, root);
            assert_eq!(fs::read(root.join("user-data"))?, b"keep me");
            assert_eq!(fs::read(target.join(EXE))?, b"fixture");
            let mut zip = zip::ZipWriter::new(File::create(&asset)?);
            zip.start_file(EXE, zip::write::SimpleFileOptions::default())?;
            zip.write_all(b"incomplete")?;
            zip.finish()?;
            assert!(install_portable(&root, &asset, &version).is_err());
            assert_eq!(fs::read_dir(&base)?.count(), 3);
            Ok(())
        })();
        let _ = fs::remove_dir_all(&base);
        result
    }
}
