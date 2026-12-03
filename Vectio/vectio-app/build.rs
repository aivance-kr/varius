fn main() {
    // 앱 명령마다 `allow-<명령>` 권한을 만든다. 원격(허브) 페이지에는 capability로 필요한 것만 연다
    let manifest = tauri_build::AppManifest::new().commands(&[
        "get_server_url",
        "set_server_url",
        "copy_image",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("Tauri 빌드 설정을 만들지 못했습니다");
}
