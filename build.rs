fn main() {
    if std::env::var("TARGET").unwrap().ends_with("windows-msvc") {
        let path = std::env::current_dir().unwrap().join("dist/nya.res");
        println!("cargo:rerun-if-changed=dist/nya.res");
        assert!(path.exists(), "Run npm ci and npm run build first.");
        println!(
            "cargo:rustc-link-arg-bin=NyaTuber-Studio={}",
            path.display()
        );
    }
}
