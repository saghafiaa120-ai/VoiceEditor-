fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = std::env::var("OUT_DIR").unwrap() + "/icon.o";
    assert!(std::process::Command::new("windres")
        .args(["assets/app.rc", "-O", "coff", "-o", &out])
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={out}");
}
