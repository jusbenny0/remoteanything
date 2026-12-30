//! Gives the program its icon on Windows.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        const ICON: &str = "../../packaging/windows/remoteanything.ico";
        println!("cargo::rerun-if-changed={ICON}");
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(ICON).set("FileDescription", "RemoteAnything");
        resource.compile().expect("the icon can be added");
    }
}
