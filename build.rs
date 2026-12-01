fn main() {
    // 把 .ico 编进 exe，资源管理器里显示的就是这个图标
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("ui/app.ico");
        res.set("ProductName", "工时记录");
        res.set("FileDescription", "工时记录 · 云创 HR 考勤同步");
        res.set("ProductVersion", "2.0.0");
        res.set("FileVersion", "2.0.0");
        res.set_version_info(winres::VersionInfo::PRODUCTVERSION, 0x0002_0000_0000_0000);
        res.set_version_info(winres::VersionInfo::FILEVERSION, 0x0002_0000_0000_0000);
        if let Err(e) = res.compile() {
            println!("cargo:warning=设置图标失败：{e}");
        }
    }

    slint_build::compile("ui/app-window.slint").expect("Slint 界面编译失败");
}