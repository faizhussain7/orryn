fn main() {
    println!("cargo:rerun-if-changed=packaging/windows");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("packaging/windows/orryn.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("embed Windows resources");
    }
}
