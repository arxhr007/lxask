// llama.cpp's CPU backend repacks quantized weights into buffers of its own at load,
// unless ggml is built with GGML_CPU_REPACK=OFF (llama-cpp-sys-2 hands every GGML_*
// variable to cmake). Repacked weights must not be mmapped: the file's pages would stay
// resident beside the copy. Without repacking, mmap is the faster way to load, so the
// two go together: `lxask_mmap` is set exactly when this build turns repacking off.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(lxask_mmap)");
    println!("cargo::rerun-if-env-changed=GGML_CPU_REPACK");
    let off = std::env::var("GGML_CPU_REPACK")
        .is_ok_and(|v| matches!(v.trim().to_ascii_uppercase().as_str(), "OFF" | "0" | "FALSE" | "NO" | "N"));
    if off {
        println!("cargo::rustc-cfg=lxask_mmap");
    }
}
