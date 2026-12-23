fn main() {
    println!("cargo:rerun-if-changed=assets/kaudio.ico");
    println!("cargo:rerun-if-changed=assets/kaudio.rc");
    let major = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    let version = env!("CARGO_PKG_VERSION");
    let macros = [
        format!("KAUDIO_FILE_VERSION={major},{minor},{patch},0"),
        format!("KAUDIO_VERSION_TEXT=\"{version}\""),
    ];
    embed_resource::compile("assets/kaudio.rc", embed_resource::ParamsMacros(macros))
        .manifest_required()
        .expect("compilar los recursos de Windows");
}
