use std::{
    env,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{self, Command, ExitStatus},
};

const REQUIRED_FILES: &[&str] = &[
    "runtime/node.exe",
    "server.js",
    "public/index.html",
    "node_modules/express/package.json",
    "node_modules/qrcode/package.json",
];

fn install_dir(executable: &Path) -> io::Result<&Path> {
    executable
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| io::Error::other("Could not locate the Flect preview folder."))
}

fn data_dir(root: &Path, local_app_data: Option<PathBuf>) -> io::Result<PathBuf> {
    if root.join("installed-preview.flag").is_file() {
        return local_app_data
            .filter(|path| path.is_absolute())
            .map(|path| path.join("Flect").join("Preview"))
            .ok_or_else(|| io::Error::other("Windows LOCALAPPDATA is unavailable."));
    }
    Ok(root.to_path_buf())
}

fn server_command(root: &Path) -> io::Result<Command> {
    for file in REQUIRED_FILES {
        if !root.join(file).is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Missing {file}. Extract the entire preview ZIP and try again."),
            ));
        }
    }

    let runtime_name = if root.join("scrcpy-runtime").exists() {
        "scrcpy-runtime"
    } else {
        "scrcpy-win64"
    };
    for binary in ["adb.exe", "scrcpy.exe"] {
        if !root.join(runtime_name).join(binary).is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Missing {runtime_name}/{binary}. Reinstall or extract the full preview."),
            ));
        }
    }
    let data = data_dir(root, env::var_os("LOCALAPPDATA").map(PathBuf::from))?;
    std::fs::create_dir_all(&data)?;
    let mut command = Command::new(root.join("runtime/node.exe"));
    command
        .arg(root.join("server.js"))
        .current_dir(root)
        .env("FLECT_PREVIEW_DATA_DIR", data);
    Ok(command)
}

fn launch(executable: PathBuf) -> io::Result<ExitStatus> {
    let root = install_dir(&executable)?;
    println!("Starting Flect at http://localhost:3000");
    println!("Keep this window open while using the dashboard.");
    server_command(root)?.status()
}

fn main() {
    let no_pause = env::args_os().skip(1).any(|arg| arg == "--no-pause");
    let code = match env::current_exe().and_then(launch) {
        Ok(status) if status.success() => 0,
        Ok(status) => {
            eprintln!("Flect stopped ({status}). See the message above for details.");
            status.code().unwrap_or(1)
        }
        Err(error) => {
            eprintln!("Could not start Flect: {error}");
            1
        }
    };
    if code != 0 && !no_pause && io::stdin().is_terminal() {
        eprint!("Press Enter to close.");
        let _ = io::stderr().flush();
        let _ = io::stdin().read_line(&mut String::new());
    }
    process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::SystemTime};

    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new() -> Self {
            let id = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = env::temp_dir().join(format!("flect preview {} {id}", process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolves_install_directory_from_the_executable() {
        let folder = TestFolder::new();
        assert_eq!(
            install_dir(&folder.0.join("flect-preview.exe")).unwrap(),
            folder.0
        );
    }

    #[test]
    fn missing_files_are_reported_before_spawning() {
        let folder = TestFolder::new();
        let error = server_command(&folder.0).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("runtime/node.exe"));
    }

    #[test]
    fn only_installed_preview_uses_local_app_data() {
        let folder = TestFolder::new();
        let local = TestFolder::new();
        assert_eq!(
            data_dir(&folder.0, Some(local.0.clone())).unwrap(),
            folder.0
        );
        fs::write(folder.0.join("installed-preview.flag"), []).unwrap();
        assert_eq!(
            data_dir(&folder.0, Some(local.0.clone())).unwrap(),
            local.0.join("Flect").join("Preview")
        );
        assert!(data_dir(&folder.0, None).is_err());
    }

    #[test]
    fn uses_bundled_runtime_and_a_working_directory_with_spaces() {
        let folder = TestFolder::new();
        for file in REQUIRED_FILES
            .iter()
            .copied()
            .chain(["scrcpy-runtime/adb.exe", "scrcpy-runtime/scrcpy.exe"])
        {
            let path = folder.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }

        let command = server_command(&folder.0).unwrap();
        assert_eq!(command.get_program(), folder.0.join("runtime/node.exe"));
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [folder.0.join("server.js").as_os_str()]
        );
        assert_eq!(command.get_current_dir(), Some(folder.0.as_path()));
    }
}
