//! On Windows the program file carries its icon and version.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        let mut about = winresource::WindowsResource::new();
        about.set_icon("../../../build/icons/plottracer.ico").set("ProductName", "PlotTracer").set("FileDescription", "PlotTracer").set("CompanyName", "Katalyst Nord AB");
        about.compile().expect("the program's icon and version");
    }
}
