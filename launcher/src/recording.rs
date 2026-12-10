use std::{
    io,
    path::{Path, PathBuf},
};

pub fn destination(root: &Path, data: &Path, timestamp: u128) -> io::Result<PathBuf> {
    select_destination(crate::is_installed(root), data, timestamp, videos_dir)
}

fn select_destination(
    installed: bool,
    data: &Path,
    timestamp: u128,
    videos: impl FnOnce() -> io::Result<PathBuf>,
) -> io::Result<PathBuf> {
    if !installed {
        return Ok(data
            .join("recordings")
            .join(format!("recording_{timestamp}.mp4")));
    }
    let folder = videos()?;
    if !folder.is_absolute() {
        return Err(io::Error::other(
            "Windows did not return a valid Videos path.",
        ));
    }
    // The Videos folder may be shared by several instances. Use a distinct
    // name so a new scrcpy process cannot overwrite an existing clip.
    let unique = uuid::Uuid::new_v4().simple().to_string();
    Ok(folder.join(format!("Flect-recording_{timestamp}_{unique}.mp4")))
}

#[cfg(windows)]
fn videos_dir() -> io::Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr, slice};
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY},
    };

    let mut path = ptr::null_mut();
    // Query the current user's location, including any redirection. Directory
    // creation and validation are handled by the caller when recording begins.
    let result = unsafe {
        SHGetKnownFolderPath(
            &FOLDERID_Videos,
            KF_FLAG_DONT_VERIFY as u32,
            ptr::null_mut(),
            &mut path,
        )
    };
    let answer = if result >= 0 && !path.is_null() {
        // The Shell API returns a NUL-terminated UTF-16 string owned by the caller.
        let wide = unsafe {
            let mut length = 0;
            while *path.add(length) != 0 {
                length += 1;
            }
            slice::from_raw_parts(path, length)
        };
        Ok(PathBuf::from(OsString::from_wide(wide)))
    } else {
        Err(io::Error::other(format!(
            "Windows Videos folder lookup failed (0x{result:08X})."
        )))
    };
    // Microsoft requires freeing the allocation even when the lookup fails.
    unsafe { CoTaskMemFree(path.cast()) };
    answer
}

#[cfg(not(windows))]
fn videos_dir() -> io::Result<PathBuf> {
    Err(io::Error::other(
        "The Windows Videos folder is unavailable.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_recording_stays_in_the_bundle_without_querying_videos() {
        let data = std::env::temp_dir().join("portable Flect");
        let path = select_destination(false, &data, 123, || {
            panic!("portable should not query Videos")
        })
        .unwrap();
        assert_eq!(path, data.join("recordings").join("recording_123.mp4"));
    }

    #[test]
    fn installed_recording_goes_directly_to_the_redirected_videos_folder() {
        let base = std::env::temp_dir();
        let data = base.join("App Data");
        let videos = base.join("My Redirected Videos");
        let clip = || select_destination(true, &data, 123, || Ok(videos.clone())).unwrap();
        let first = clip();
        assert_eq!(first.parent(), Some(videos.as_path()));
        assert!(first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("Flect-recording_123_"));
        assert_eq!(first.extension().unwrap(), "mp4");
        assert_ne!(first, clip());
    }

    #[test]
    fn installed_recording_never_falls_back_to_hidden_app_data() {
        let data = std::env::temp_dir().join("App Data");
        assert!(
            select_destination(true, &data, 123, || Err(io::Error::other("Videos missing")))
                .is_err()
        );
        assert!(select_destination(true, &data, 123, || Ok(PathBuf::from("relative"))).is_err());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_installed_mode_uses_the_actual_shell_folder() {
        let root =
            std::env::temp_dir().join(format!("flect-recording-test-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&root).await.unwrap();
        tokio::fs::write(root.join("installed-preview.flag"), [])
            .await
            .unwrap();
        let path = destination(&root, &root.join("LocalAppData"), 123);
        tokio::fs::remove_dir_all(&root).await.unwrap();
        let path = path.unwrap();
        let folder = videos_dir().unwrap();
        assert!(folder.is_absolute());
        assert_eq!(path.parent(), Some(folder.as_path()));
        assert!(!path.starts_with(root));
    }
}
