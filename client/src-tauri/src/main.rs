// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // On Linux (WebKitGTK) the DMABUF renderer can crash the web process
    // (WebKitWebProcess aborts) on virtual GPUs such as QEMU/virtio-gpu.
    // Fall back to the non-DMABUF path; other platforms are untouched.
    #[cfg(target_os = "linux")]
    std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    muorg::run();
}
