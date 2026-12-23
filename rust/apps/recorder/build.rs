fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("FileDescription", "西部计划工作记录器 - 甘特图与智能总结");
        resource.set("ProductName", "西部计划工作记录器");
        resource.set("FileVersion", "2.0.0.0");
        resource.set("ProductVersion", "2.0.0.0");
        resource.set("LegalCopyright", "Copyright © 2026");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=Windows icon resource was skipped: {error}");
        }
    }
}
