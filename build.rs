fn main() {
    println!("cargo:rerun-if-changed=packaging/windows");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("packaging/windows/orryn.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("embed Windows resources");
        #[cfg(feature = "llm")]
        graphics();
    }
    #[cfg(feature = "llm")]
    ear();
}

#[cfg(feature = "llm")]
fn graphics() {
    println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
    println!("cargo:rustc-link-lib=delayimp");
}

#[cfg(feature = "llm")]
fn ear() {
    println!("cargo:rerun-if-changed=src/voice/ear.cpp");
    println!("cargo:rerun-if-changed=third_party/whisper");
    let shared = std::env::var("DEP_LLAMA_GGML_CMAKE_DIR").expect("ggml comes from llama-cpp-sys-2");
    let headers = std::path::Path::new(&shared).join("../../include");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file("src/voice/ear.cpp")
        .include("third_party/whisper")
        .include(headers)
        .flag_if_supported("/utf-8")
        .flag_if_supported("/bigobj")
        .define("_CRT_SECURE_NO_WARNINGS", None)
        .opt_level(2)
        .warnings(false)
        .compile("orryn_ear");
}
