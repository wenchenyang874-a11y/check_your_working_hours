# CYWH

从云创 HR（`yunchuang.talkweb.com.cn`）拉取考勤打卡数据，自动算出工时与工资天数的小工具。
Rust + Slint 写的原生 Windows 桌面程序，编译产物是一个绿色 exe，不用安装，也不依赖浏览器。

一开始是同事写的一个 HTML 页面，后来重写成现在这样：启动快、字体固定、不会因为浏览器版本不同长得不一样。

## 功能

- 登录云创 HR（工号、密码、图形验证码），登录态存在本地，过期会自动提示重新登录
- 单月同步；选定范围同步，最多 4 个月并发，网络失败自动重试三次
- 表格里的「上班」「下班」可以直接改，支持 `9`、`930`、`0930`、`9:30`、`093015`、`9.30`、`9点30分15秒` 等写法
- 顶栏年月可以直接输入 `2026-11` 或 `202611` 回车跳转，也可以点开面板选年月，面板里的年份能手动输入
- 「备注」列可编辑；「工资天数修正」可填调整值
- Excel 导入导出，一个月一个工作表
- 右下角气泡提示同步结果，悬停不消失，点开可以看完整内容
- 顶栏左侧有 GitHub 图标按钮，点击打开项目仓库
- 「检查更新」按钮会在启动后和每 6 小时自动查 GitHub Releases；发现新版本时按钮变红显示「有更新~」，点一下自动下载安装包（可取消），下载完自动拉起安装程序覆盖安装

## 统计口径

- **月均工时** = 有效打卡工时 ÷ 有效出勤天数
- **工资天数** = 用于折算工资的天数，含节假日和年假
- **奉献工时** = 实际工时与 8 小时的差值累计

出差日的口径：不论当天有没有打卡，工资天数都算 1 天；当天的工时不进奉献工时，也不进月均工时。

整天请假的日子，分子和分母都不计，所以月均工时和 HR 系统报表会有零点几小时的差异（系统那边把整天请假按 8 小时算进总量）。这个差异是刻意的，不是 bug。

工时窗口：`05:00–12:00`、`13:30–17:30`、`18:00–次日 05:00`，中午和傍晚的两段休息不计。

## 安装与卸载

发布版是一个安装包 `cywh-install-X.Y.Z.exe`（Inno Setup 打包）：

- 默认装到当前用户的 `%LOCALAPPDATA%\Programs\CYWH`，不需要管理员权限
- 安装向导里可以选择安装位置；选择「为所有用户安装」会装到 Program Files，走 UAC
- 自动创建开始菜单和桌面快捷方式，并登记到「应用和功能」
- 卸载：开始菜单的「卸载 CYWH」、「应用和功能」里卸载，或安装目录下的 `unins000.exe`
- 卸载不会删数据，`%LOCALAPPDATA%\工时工具` 需要手动清理

## 编译

需要 Rust（MSVC 工具链，1.80 以上）和 Windows SDK。

```powershell
cargo build --release
# 产物：target\release\gongshi.exe
```

release 配置开了 `opt-level=z`、`lto`、`strip`、`panic=abort`，大约一分半出一版，成品 17 MB 左右。

字体（霞鹜文楷等宽）在 `ui/fonts/` 下，通过 `ui/app-window.slint` 的 `@font-face` 编进 exe，所以别的机器不需要装字体。

## 发版

版本号要同时改三处：`Cargo.toml` 的 `version`、`build.rs` 里的 `ProductVersion` / `FileVersion` 字符串、以及 `build.rs` 里两个 `set_version_info` 的数字（`0x0002_0001_0000_0000` 对应 2.1.0）。

改好版本号以后，一条命令出全部产物：

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-release.ps1
```

它会跑测试、编译 release、用 Inno Setup 打 `dist\cywh-install-X.Y.Z.exe`，再打便携包和源码包两个压缩包。
需要装 Inno Setup 6（编译器 `ISCC.exe` 默认在 `%LOCALAPPDATA%\Programs\Inno Setup 6`）。

之后提交、打标签、推代码，在 GitHub 上发 Release 并上传三个文件。


## 数据位置

```
%LOCALAPPDATA%\工时工具\
    session.json      登录态（含令牌，别外传）
    last-job.json     上次用的工号
    data\YYYY-MM.json 各月打卡缓存
    app.log           运行日志
```

删掉整个目录等于重置：下次启动会要求重新登录，历史缓存也没了。

调试版改用独立的 `%LOCALAPPDATA%\工时工具-debug\`，不会读取或覆盖正式版的登录态、账号、缓存、日志和更新下载。验证码与登录请求的临时文件按进程区分，支持同时运行调试版和正式版。

## 项目结构

```
src\main.rs       入口、界面回调、状态管理、同步与渲染
src\api.rs        HR 接口：登录、验证码、月度考勤、请假、签名
src\compute.rs    工时计算、时间字符串解析、月统计
src\excel.rs      Excel 导入导出
src\holidays.rs   节假日与调休表
src\store.rs      本地数据读写
src\filedlg.rs    Win32 文件对话框
src\ime.rs        输入法隔离（历史遗留，当前界面用原生输入框）
src\md5.rs        MD5，接口签名用
ui\app-window.slint  主界面
ui\theme.slint       配色与通用控件
ui\fonts\            内嵌字体
packaging\               安装包脚本（Inno Setup）与发版脚本
docs\                    使用说明、踩坑记录
```

## 文档

- `CHANGELOG.md`：更新日志，按 Keep a Changelog 组织
- `AGENTS.md`：给 AI 协作者看的约定、命令和红线
- `docs/PITFALLS.md`：踩过的坑，改代码前值得先扫一遍

## 已知限制

- 接口签名依赖 HR 前端的固定密钥，对方改签名方案就得跟着改 `src/api.rs`
- 出差日按审批记录自动识别，依赖 `vacType` 字段；如果公司把出差记在别处，会退化成普通工作日
- 同步是阻塞式后台线程 + 回调刷 UI，没有做增量更新
