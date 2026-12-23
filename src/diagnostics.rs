use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_PENDING_LINES: usize = 256;

static ENABLED: AtomicBool = AtomicBool::new(false);
static FLUSHING: AtomicBool = AtomicBool::new(false);
static PENDING: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
static FILE_SYNC: OnceLock<Mutex<()>> = OnceLock::new();

pub fn set_enabled(enabled: bool) {
    if enabled {
        ENABLED.store(true, Ordering::Release);
        write(
            "diagnostics.enabled",
            &format!(
                "version={} architecture={}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::ARCH
            ),
        );
    } else if ENABLED.load(Ordering::Acquire) {
        write("diagnostics.disabled", "");
        ENABLED.store(false, Ordering::Release);
    }
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn write(event: &str, details: &str) {
    if !is_enabled() {
        return;
    }

    let (seconds, millis) = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| (duration.as_secs(), duration.subsec_millis()))
        .unwrap_or_default();
    let line = format!(
        "{seconds}.{millis:03}Z {} {}",
        sanitize(event),
        sanitize(details)
    );

    let pending = PENDING.get_or_init(|| Mutex::new(VecDeque::new()));
    let mut pending = pending.lock().unwrap();
    if pending.len() == MAX_PENDING_LINES {
        pending.pop_front();
    }
    pending.push_back(line);
    drop(pending);

    if !FLUSHING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(flush_background);
    }
}

pub fn export(destination: &Path) -> io::Result<()> {
    flush()?;
    let _file_guard = FILE_SYNC.get_or_init(|| Mutex::new(())).lock().unwrap();
    let folder = diagnostics_folder()?;
    let full_destination = absolute_path(destination)?;
    for name in ["diagnostics.log", "diagnostics.previous.log"] {
        if full_destination == folder.join(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Choose a destination outside the diagnostics folder.",
            ));
        }
    }

    let current = folder.join("diagnostics.log");
    let previous = folder.join("diagnostics.previous.log");
    if !current.exists() && !previous.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "No diagnostic events are available yet. Enable logging, reproduce the issue, then export again.",
        ));
    }

    let mut output = String::from(
        "OLED Saver diagnostics - UTC timestamps; no typed text, key codes, or window titles.\r\n",
    );
    for source in [&previous, &current] {
        if source.exists() {
            output.push_str(&fs::read_to_string(source)?);
        }
    }
    fs::write(full_destination, output)
}

fn flush_background() {
    loop {
        if flush_pending().is_err() {
            FLUSHING.store(false, Ordering::Release);
            return;
        }

        let pending = PENDING.get_or_init(|| Mutex::new(VecDeque::new()));
        let guard = pending.lock().unwrap();
        if guard.is_empty() {
            FLUSHING.store(false, Ordering::Release);
            return;
        }
        drop(guard);
    }
}

fn flush() -> io::Result<()> {
    flush_pending()
}

fn flush_pending() -> io::Result<()> {
    let pending = PENDING.get_or_init(|| Mutex::new(VecDeque::new()));
    let mut queued = pending.lock().unwrap();
    if queued.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = queued.drain(..).collect();
    drop(queued);

    let _file_guard = FILE_SYNC.get_or_init(|| Mutex::new(())).lock().unwrap();
    if let Err(error) = append_lines(&diagnostics_folder()?, &lines) {
        let mut queued = pending.lock().unwrap();
        for line in lines.into_iter().rev() {
            queued.push_front(line);
        }
        return Err(error);
    }
    Ok(())
}

fn append_lines(folder: &Path, lines: &[String]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let current = folder.join("diagnostics.log");
    let previous = folder.join("diagnostics.previous.log");
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    let additional_size = text.len() as u64;

    if current.exists()
        && fs::metadata(&current)?
            .len()
            .saturating_add(additional_size)
            > MAX_FILE_BYTES
    {
        if previous.exists() {
            fs::remove_file(&previous)?;
        }
        fs::rename(&current, &previous)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(current)?;
    file.write_all(text.as_bytes())?;
    file.flush()
}

fn diagnostics_folder() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join(crate::settings::DATA_FOLDER).join("Diagnostics"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is not set"))
}

fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character == '\r' || character == '\n' {
                ' '
            } else {
                character
            }
        })
        .take(240)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_entries_are_single_line_and_bounded() {
        let sanitized = sanitize(&format!("event\r\n{}", "x".repeat(300)));
        assert!(!sanitized.contains('\r'));
        assert!(!sanitized.contains('\n'));
        assert_eq!(sanitized.chars().count(), 240);
    }

    #[test]
    fn log_rotation_keeps_only_the_current_and_previous_files() {
        let directory = std::env::temp_dir().join(format!(
            "oled-saver-diagnostics-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&directory).unwrap();
        let current = directory.join("diagnostics.log");
        fs::write(&current, vec![b'x'; MAX_FILE_BYTES as usize]).unwrap();

        append_lines(&directory, &["next event".into()]).unwrap();

        assert_eq!(
            fs::read_to_string(directory.join("diagnostics.previous.log"))
                .unwrap()
                .len(),
            MAX_FILE_BYTES as usize
        );
        assert!(fs::read_to_string(&current).unwrap().contains("next event"));
        fs::remove_dir_all(directory).unwrap();
    }
}
