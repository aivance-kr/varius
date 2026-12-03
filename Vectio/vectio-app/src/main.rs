// 릴리스 빌드에서 Windows 콘솔 창을 띄우지 않는다
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 탐색기 보내기·Finder 빠른 동작이 파일 경로를 넘겨 실행하면 창 없이 올리고 끝낸다
    if let Some(code) = vectio_app_lib::share::run_if_requested() {
        std::process::exit(code);
    }
    vectio_app_lib::run();
}
