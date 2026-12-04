//! Embeds the application icon and version information in the Windows executable.

fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/errol.ico");
        res.set("ProductName", "Errol");
        res.set("FileDescription", "Errol - physical data model editor");
        res.compile().expect("failed to embed the Windows resources");
    }
}
