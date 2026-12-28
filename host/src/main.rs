//! Starts everything the bot needs inside one server: the database, the bot with its API, and the site.
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::{
        fs::PermissionsExt,
        process::{CommandExt, ExitStatusExt},
    },
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

const SETTINGS: &str = "DISCORD_TOKEN=\nOWNER_ID=\nDISCORD_CLIENT_SECRET=\nDASHBOARD_URL=\n";
const RELEASES: &str = "https://github.com/sayrzs/code-tech-bot/releases/download";
const NOBODY: u32 = 65534;
const TERM: i32 = 15;
const INT: i32 = 2;

type Result<T> = std::result::Result<T, String>;

unsafe extern "C" {
    fn signal(number: i32, handler: extern "C" fn(i32)) -> usize;
    fn kill(pid: i32, number: i32) -> i32;
    fn geteuid() -> u32;
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn stop(_: i32) {
    STOP.store(true, Ordering::Relaxed);
}

fn say(text: &str) {
    println!("[start] {text}");
}

fn at<T>(what: &Path, result: io::Result<T>) -> Result<T> {
    result.map_err(|e| format!("{}: {e}", what.display()))
}

fn run(command: &mut Command) -> Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{name} failed ({status})")),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

/// `.env` as written by the user, over the panel's own variables.
fn settings(root: &Path) -> Result<BTreeMap<String, String>> {
    let path = root.join(".env");
    if !path.exists() {
        at(&path, fs::write(&path, SETTINGS))?;
    }
    let mut values: BTreeMap<String, String> =
        std::env::vars().filter(|(_, v)| !v.is_empty()).collect();
    for line in at(&path, fs::read_to_string(&path))?.lines() {
        let line = line.trim();
        if let Some((key, value)) = line.split_once('=').filter(|_| !line.starts_with('#')) {
            let value = value.trim().trim_matches(['"', '\'']);
            if !value.is_empty() {
                values.insert(key.trim().to_owned(), value.to_owned());
            }
        }
    }
    Ok(values)
}

/// Runs on the Node that came with the first package, so nothing has to be installed.
const DOWNLOAD: &str = r#"
import { createHash } from "node:crypto";
import { writeFileSync } from "node:fs";
const [, url, file] = process.argv;
const response = await fetch(url, { signal: AbortSignal.timeout(300000) });
if (!response.ok) throw new Error(`HTTP ${response.status}`);
const data = Buffer.from(await response.arrayBuffer());
writeFileSync(file, data);
console.log(createHash("sha256").update(data).digest("hex"));
"#;

/// Replace the bot and the site with the release named in VERSION. The checksum there decides what
/// may run: a file that does not match it is never unpacked.
fn update(root: &Path, runtime: &Path, version: &str, checksum: &str) -> Result<()> {
    let folder = root.join("update");
    if folder.exists() {
        at(&folder, fs::remove_dir_all(&folder))?;
    }
    at(&folder, fs::create_dir_all(&folder))?;
    let file = folder.join("app.tar.gz");
    let output = Command::new(runtime.join("node"))
        .args(["--input-type=module", "-e", DOWNLOAD])
        .arg(format!("{RELEASES}/{version}/app.tar.gz"))
        .arg(&file)
        .env_clear()
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("download: {e}"))?;
    if !output.status.success() {
        return Err("the download failed".into());
    }
    if String::from_utf8_lossy(&output.stdout).trim() != checksum {
        return Err("the download does not match its checksum".into());
    }
    run(Command::new("tar")
        .arg("-xzf")
        .arg(&file)
        .arg("-C")
        .arg(&folder))?;
    // The database is not running yet, so this copy is complete. It is the way back from a bad update.
    let data = root.join("data/database");
    if data.exists() {
        let copy = root.join("data/database-before-update");
        if copy.exists() {
            at(&copy, fs::remove_dir_all(&copy))?;
        }
        run(Command::new("cp").arg("-a").arg(&data).arg(&copy))?;
    }
    for part in ["guild-desk", "site"] {
        let (new, old) = (folder.join(part), runtime.join(part));
        at(&old, fs::rename(&old, folder.join(format!("old-{part}"))))?;
        at(&new, fs::rename(&new, &old))?;
    }
    let done = runtime.join("VERSION");
    at(&done, fs::write(&done, version))?;
    let _ = fs::remove_dir_all(&folder);
    Ok(())
}

fn unpack(root: &Path, version: &str) -> Result<PathBuf> {
    let runtime = root.join("runtime");
    if fs::read_to_string(runtime.join("VERSION")).is_ok_and(|v| v == version) {
        return Ok(runtime);
    }
    say("Unpacking, this happens once per version...");
    if runtime.exists() {
        at(&runtime, fs::remove_dir_all(&runtime))?;
    }
    run(Command::new("tar")
        .arg("-xzf")
        .arg(root.join("runtime.tar.gz"))
        .arg("-C")
        .arg(root))?;
    Ok(runtime)
}

/// The database listens on a socket inside this server only, never on a port.
fn database(root: &Path, runtime: &Path) -> Result<(Child, String)> {
    let data = root.join("data/database");
    // Outside this folder: a socket in here makes the panel's backups fail.
    let sockets = std::env::temp_dir().join("guild-desk");
    let _ = fs::remove_dir_all(root.join("data/socket"));
    if !data.join("PG_VERSION").exists() {
        at(&data, fs::create_dir_all(root.join("data")))?;
        run(Command::new("cp")
            .arg("-a")
            .arg(runtime.join("database"))
            .arg(&data))?;
    }
    at(&sockets, fs::create_dir_all(&sockets))?;
    for private in [&data, &sockets] {
        at(
            private,
            fs::set_permissions(private, fs::Permissions::from_mode(0o700)),
        )?;
    }
    // Left behind when the server was killed; nothing else can be running in here.
    let _ = fs::remove_file(data.join("postmaster.pid"));
    let mut command = Command::new(runtime.join("postgres/bin/postgres"));
    command.arg("-D").arg(&data).arg("-k").arg(&sockets);
    for option in [
        "listen_addresses=",
        "shared_buffers=64MB",
        "max_connections=40",
        "log_min_messages=fatal",
        // Saves do not wait for a slow disk. A crash can lose the last second, never damage data.
        "synchronous_commit=off",
    ] {
        command.arg("-c").arg(option);
    }
    // PostgreSQL refuses to run as root.
    if unsafe { geteuid() } == 0 {
        run(Command::new("chown")
            .arg("-R")
            .arg(NOBODY.to_string())
            .args([&data, &sockets]))?;
        command.uid(NOBODY).gid(NOBODY);
    }
    let mut child = command
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| format!("database: {e}"))?;
    let ready = sockets.join(".s.PGSQL.5432");
    let started = Instant::now();
    while !ready.exists() {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("the database stopped ({status})"));
        }
        if started.elapsed() > Duration::from_secs(60) {
            return Err("the database did not start in a minute".into());
        }
        sleep(Duration::from_millis(100));
    }
    let url = format!(
        "postgres://postgres@localhost/guild_desk?host={}",
        sockets.display()
    );
    Ok((child, url))
}

fn end(name: &str, child: &mut Child, number: i32) {
    unsafe { kill(child.id() as i32, number) };
    let started = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if started.elapsed() > Duration::from_secs(20) {
            say(&format!("{name} did not stop in time"));
            let _ = child.kill();
            let _ = child.wait();
        }
        sleep(Duration::from_millis(50));
    }
}

fn start(root: &Path) -> Result<()> {
    if cfg!(not(all(target_os = "linux", target_arch = "x86_64"))) {
        return Err("this package is built for 64-bit Intel and AMD Linux servers".into());
    }
    let mut values = settings(root)?;
    let missing: Vec<&str> = ["DISCORD_TOKEN", "OWNER_ID"]
        .into_iter()
        .filter(|k| !values.contains_key(*k))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "open the .env file, fill in {}, then start again",
            missing.join(" and ")
        ));
    }
    let wanted = at(
        &root.join("VERSION"),
        fs::read_to_string(root.join("VERSION")),
    )?;
    // "version checksum" is downloaded; "version" alone comes from the uploaded package.
    let (runtime, version) = match wanted.trim().split_once(' ') {
        Some((version, checksum)) => {
            let runtime = root.join("runtime");
            let current = || fs::read_to_string(runtime.join("VERSION"));
            if current().is_err() {
                unpack(root, "")?;
            }
            if !current().is_ok_and(|v| v == version) {
                say(&format!("Downloading version {version}..."));
                if let Err(problem) = update(root, &runtime, version, checksum) {
                    say(&format!(
                        "Update skipped, {problem}. Starting the version already here."
                    ));
                }
            }
            let version = at(&runtime, current())?;
            (runtime, version)
        }
        None => {
            let version = wanted.trim().to_owned();
            (unpack(root, &version)?, version)
        }
    };
    let port = values
        .get("SITE_PORT")
        .or_else(|| values.get("SERVER_PORT"))
        .cloned()
        .unwrap_or_else(|| "26006".into());
    if !values.contains_key("DASHBOARD_URL") {
        say("DASHBOARD_URL is empty, so dashboard links and sign-in will not work.");
    }

    let mut running: Vec<(&str, Child, i32)> = Vec::new();
    let mut outcome = Ok(());
    if values.contains_key("DATABASE_URL") {
        say("Using the database from DATABASE_URL.");
    } else {
        say("Starting the database...");
        let (child, url) = database(root, &runtime)?;
        running.push(("database", child, INT));
        values.insert("DATABASE_URL".into(), url);
    }
    values.insert("HOST".into(), "127.0.0.1".into());
    values.insert("PORT".into(), "8080".into());
    values.remove("API_URL");

    let desk = runtime.join("guild-desk");
    let registered = root.join("data/commands-registered");
    if !fs::read_to_string(&registered).is_ok_and(|v| v == version) {
        say("Registering the slash commands...");
        match run(Command::new(&desk).arg("register-global").envs(&values)) {
            Ok(()) => {
                let _ = fs::create_dir_all(root.join("data"));
                at(&registered, fs::write(&registered, &version))?;
            }
            Err(_) => {
                outcome = Err("Discord refused the bot; check DISCORD_TOKEN in .env".to_owned())
            }
        }
    }
    if outcome.is_ok() {
        say("Starting the bot...");
        match Command::new(&desk)
            .arg("serve")
            .envs(&values)
            .stdin(Stdio::null())
            .spawn()
        {
            Ok(child) => running.push(("bot", child, TERM)),
            Err(e) => outcome = Err(format!("bot: {e}")),
        }
    }
    if outcome.is_ok() {
        say(&format!("Starting the site on port {port}..."));
        // The site gets no secrets.
        let site = Command::new(runtime.join("node"))
            .arg("--max-old-space-size=384")
            .arg(runtime.join("site/server.js"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("NODE_ENV", "production")
            .env("HOSTNAME", "0.0.0.0")
            .env("PORT", &port)
            .env("API_URL", "http://127.0.0.1:8080")
            .stdin(Stdio::null())
            .spawn();
        match site {
            Ok(child) => running.push(("site", child, TERM)),
            Err(e) => outcome = Err(format!("site: {e}")),
        }
    }
    while outcome.is_ok() && !STOP.load(Ordering::Relaxed) {
        for (name, child, _) in &mut running {
            if let Ok(Some(status)) = child.try_wait() {
                let how = status.code().map_or_else(
                    || format!("signal {}", status.signal().unwrap_or(0)),
                    |code| format!("code {code}"),
                );
                outcome = Err(format!("the {name} stopped ({how}); the reason is above"));
            }
        }
        sleep(Duration::from_millis(500));
    }
    say("Stopping...");
    // Last in, first out, so the database goes after everything that uses it.
    for (name, child, number) in running.iter_mut().rev() {
        end(name, child, *number);
    }
    outcome
}

fn main() -> ExitCode {
    unsafe {
        signal(TERM, stop);
        signal(INT, stop);
    }
    // Panels that type a stop command into the console instead of sending a signal.
    std::thread::spawn(|| {
        for line in io::stdin().lines().map_while(io::Result::ok) {
            if matches!(line.trim(), "stop" | "^C") {
                STOP.store(true, Ordering::Relaxed);
            }
        }
    });
    match start(Path::new(env!("CARGO_MANIFEST_DIR"))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            say(&format!("PROBLEM: {problem}"));
            ExitCode::FAILURE
        }
    }
}
