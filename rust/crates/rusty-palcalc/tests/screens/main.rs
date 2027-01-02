//! The screen tests: each file drives the real window, headless, the way a player would.
//!
//! They share one test program, because each one links the whole app (about 800 MB). Slint
//! allows one platform per process, so every screen still runs in a process of its own:
//! the test starts this program again for just that screen.
//!
//! `cargo test --workspace --test screens` runs them all, and adding `-- tree` at the end
//! runs the ones with "tree" in their name.

mod common;

/// Says which screen a process started by [`isolated`] is for.
const SCREEN: &str = "RUSTY_PALCALC_TEST_SCREEN";

/// Runs one screen in a process of its own and passes on what it printed.
fn isolated(name: &str, run: fn()) {
    if std::env::var(SCREEN).is_ok_and(|screen| screen == name) {
        return run();
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(SCREEN, name)
        .output()
        .expect("the test program starts again");
    let text = String::from_utf8_lossy(&output.stdout);
    print!("{text}");
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    // Without the count, a name that matches nothing would pass.
    assert!(
        output.status.success() && text.contains("1 passed"),
        "the {name} screen failed ({}), see above",
        output.status
    );
}

/// A module with a `run` function per screen, and a test of the same name.
macro_rules! screens {
    ($($name:ident),* $(,)?) => {
        $(mod $name;)*
        $(
            #[test]
            fn $name() {
                isolated(stringify!($name), $name::run);
            }
        )*
    };
}

screens!(
    about,
    blank_save,
    breedable,
    combos,
    custom_pals,
    dashboard,
    edit_while_searching,
    filters,
    game_pass,
    groups,
    inspector,
    load_save,
    places,
    presets,
    search_queue,
    solve,
    solve_boxes,
    target,
    theme,
    tree,
    updates,
);
