fn main() {
    // An offscreen tooling run (`--snap`, `--tree`, `--scene`, …) must not stage
    // and re-exec an app bundle first: the relaunch has no window to show, and the
    // re-exec makes a `cargo run` snapshot look like a hang.
    if !cellar_desktop_rune::headless_invocation() {
        cellar_desktop_rune::relaunch_from_app_bundle();
    }
    cellar_desktop_rune::app().run();
}
