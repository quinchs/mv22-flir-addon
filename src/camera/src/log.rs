use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

const FILE: &str = "OspreyFlir.log";
const MAX_LINES: u32 = 5000;

static LOG: Mutex<Option<(File, u32)>> = Mutex::new(None);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

pub fn now_s() -> f64 {
    START.elapsed().as_secs_f64()
}

fn folder_for(dll: &Path) -> PathBuf {
    let beside = dll.parent().unwrap_or(Path::new("."));
    beside
        .parent()
        .filter(|scripts| scripts.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Scripts")))
        .and_then(Path::parent)
        .map(|dcs| dcs.join("Logs"))
        .filter(|logs| logs.is_dir())
        .unwrap_or_else(|| beside.to_path_buf())
}

pub fn open(dll: &Path) {
    let _ = now_s();
    if let Ok(mut log) = LOG.lock() {
        *log = File::create(folder_for(dll).join(FILE)).ok().map(|file| (file, 0));
    }
}

pub fn line(text: &str) {
    if let Ok(mut log) = LOG.lock()
        && let Some((file, lines)) = log.as_mut()
        && *lines < MAX_LINES
    {
        *lines += 1;
        let _ = writeln!(file, "{:9.3} {text}", now_s());
        if *lines == MAX_LINES {
            let _ = writeln!(file, "log full, no more lines this session");
        }
    }
}
