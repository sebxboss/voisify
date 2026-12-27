fn main() {
    println!("cargo:rerun-if-changed=voisify.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // Icon, version and manifest of the exe; does nothing for other systems.
    embed_resource::compile("voisify.rc", embed_resource::NONE).manifest_required().unwrap();
}
