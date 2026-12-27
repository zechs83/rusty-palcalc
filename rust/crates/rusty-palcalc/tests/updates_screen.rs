//! Help > Check for Updates with made-up releases: nothing happens by itself, the user
//! chooses, and the program in the test's folder is replaced only after that.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use palcalc_app::updates::{System, sha256};
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{LoadSave, Target, Updates};
use slint::ComponentHandle;

const PAGE: &str = "https://github.com/zechs83/rusty-palcalc/releases";

fn archive(program: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("rusty-palcalc/rusty-palcalc", options)
        .unwrap();
    zip.write_all(program).unwrap();
    zip.finish().unwrap().into_inner()
}

/// GitHub's answers for one release, and every address asked for.
struct GitHub {
    version: &'static str,
    checksum: String,
    asked: Vec<String>,
}

fn open(
    folder: &Path,
    screen: &Screen,
    github: &Arc<Mutex<GitHub>>,
    started: &Arc<Mutex<bool>>,
) -> App {
    let web = github.clone();
    let start = started.clone();
    let updates = System {
        program: folder.join("rusty-palcalc"),
        fetch: Arc::new(move |url| {
            let mut web = web.lock().unwrap();
            web.asked.push(url.to_owned());
            let v = web.version;
            let kind = if cfg!(windows) {
                "windows-x86_64.zip"
            } else {
                "linux-x86_64.tar.gz"
            };
            let name = format!("rusty-palcalc-{v}-{kind}");
            Ok(if url.ends_with("SHA256SUMS.txt") {
                format!("{}  {name}\n", web.checksum).into_bytes()
            } else if url.ends_with(&name) {
                archive(b"new program")
            } else {
                let at = format!("{PAGE}/download/v{v}");
                format!(
                    r#"[{{"tag_name":"v{v}","prerelease":true,"body":"- **New** thing","assets":[
                    {{"name":"{name}","browser_download_url":"{at}/{name}"}},
                    {{"name":"SHA256SUMS.txt","browser_download_url":"{at}/SHA256SUMS.txt"}}]}}]"#
                )
                .into_bytes()
            })
        }),
        try_program: Arc::new(|_| Ok(())),
        start_program: Arc::new(move |_| {
            *start.lock().unwrap() = true;
            Ok(())
        }),
    };
    let app = App::new(Options {
        data_folder: folder.join("data"),
        home: String::new(),
        detect: Arc::new(Vec::new),
        pick: Arc::new(|| None),
        pick_csv: Arc::new(|| None),
        pick_save_zip: Arc::new(|_| None),
        pick_crash_log: Arc::new(|| None),
        updates,
        background: Background::InlineHoldSearch,
        save_delay: SAVE_DELAY,
    })
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    app
}

#[test]
fn updates() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("updates-screen");
    let world = common::world(&root.join("worlds"));
    let folder = root.join("program");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("rusty-palcalc"), "old program").unwrap();
    std::fs::write(folder.join("RUSTY-PALCALC.txt"), "license").unwrap();
    let program = || std::fs::read_to_string(folder.join("rusty-palcalc")).unwrap();
    let screen = headless::install(1600, 900);
    let github = Arc::new(Mutex::new(GitHub {
        version: env!("CARGO_PKG_VERSION"),
        checksum: "0".repeat(64),
        asked: Vec::new(),
    }));
    let started = Arc::new(Mutex::new(false));
    let app = open(&folder, &screen, &github, &started);
    let window = app.ui.global::<Updates>();
    let asked = || github.lock().unwrap().asked.len();

    // Opening the program and using it asks GitHub nothing.
    app.load_path(&world);
    assert!(app.ui.global::<LoadSave>().get_has_save());
    screen.advance(60_000);
    assert_eq!(asked(), 0);
    assert!(!window.get_visible());

    // The newest version already.
    window.invoke_check();
    assert_eq!(asked(), 1);
    assert!(window.get_message().contains("newest version"));
    assert!(!window.get_can_update() && !window.get_can_open_page());
    window.invoke_close();
    assert!(!window.get_visible());

    // A newer one: only looked up, and closing it changes nothing.
    github.lock().unwrap().version = "99.0.0";
    window.invoke_check();
    assert!(window.get_message().contains("99.0.0"));
    assert_eq!(window.get_notes(), "• New thing");
    assert!(window.get_can_update() && window.get_can_open_page());
    window.invoke_close();
    assert_eq!(asked(), 2);
    assert_eq!(program(), "old program");
    // Update now is only there after a check.
    window.invoke_update();
    assert_eq!(asked(), 2);

    // A damaged download is refused.
    window.invoke_check();
    window.invoke_update();
    assert!(window.get_failed(), "{}", window.get_message());
    assert!(window.get_message().contains("checksum"));
    assert!(window.get_can_open_page());
    assert_eq!(program(), "old program");
    window.invoke_close();

    // Not during a search.
    let catalogs = palcalc_app::target::Catalogs::new(palcalc_data::GameData::embedded());
    let target = app.ui.global::<Target>();
    target.invoke_species_picked(common::species(&catalogs, "Lamball"));
    app.ui.global::<rusty_palcalc::Solve>().invoke_run();
    window.invoke_check();
    assert!(!window.get_can_update());
    assert!(window.get_message().contains("searches"));
    window.invoke_close();
    assert!(app.finish_search());

    // The right one replaces the program, and the old one waits beside it.
    github.lock().unwrap().checksum = sha256(&archive(b"new program"));
    window.invoke_check();
    window.invoke_update();
    assert!(!window.get_failed(), "{}", window.get_message());
    assert!(window.get_can_restart());
    assert_eq!(program(), "new program");
    let old = folder.join("rusty-palcalc-before-update");
    assert_eq!(std::fs::read_to_string(old).unwrap(), "old program");
    assert!(!*started.lock().unwrap(), "only when asked");
    window.invoke_restart();
    assert!(*started.lock().unwrap());
    assert!(!app.ui.window().is_visible());
}
