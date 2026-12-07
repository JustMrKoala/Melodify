fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Melodify");
        res.set("FileDescription", "Melodify music player");
        let _ = res.compile();
    }
}
