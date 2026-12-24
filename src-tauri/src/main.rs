#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() {
    if std::env::args().skip(1).any(|arg| arg == "--build-info") {
        let info = sag_protocol::BuildInfo::current();
        println!("{}", serde_json::to_string(&info).expect("serialize build info"));
        return;
    }
    sag_desktop_lib::run();
}
