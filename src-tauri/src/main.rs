// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Controller detection in its own process (controller.rs).
    if aetherplay_lib::detect_child() {
        return;
    }
    // v1: the native interface, when installed beside this program.
    if aetherplay_lib::open_v1() {
        return;
    }
    aetherplay_lib::run()
}
