// Unter Windows kein zusaetzliches Konsolenfenster oeffnen.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    twistedgreen_app_lib::run()
}
