# AGENTS.md

给在这个仓库里干活的 AI 协作者看的工作约定。**产品说明、功能、编译方法、发版流程看 `README.md`；踩过的坑看 `docs/PITFALLS.md`。** 这里只写"该怎么做"和"绝对不能做什么"。

改界面或输入相关代码之前，先扫一遍 `docs/PITFALLS.md`，那里面的坑基本都流过血。

## 一句话背景

Rust + Slint 的 Windows 桌面程序，从云创 HR 拉考勤、算工时。界面文案全中文。产物是单个 exe，字体内嵌。

## 常用命令

```powershell
cargo test                 # 22 个测试，改动提交前必须过
cargo build                # debug，约 10 秒
cargo build --release      # release，约 1.5 分钟，产物 target\release\CYWH.exe
```

**构建目录注意**：如果工作区目录带了可继承的 `Mandatory Label\Low Mandatory Level`（用 `icacls "Z:\my_work\CYWH"` 能看到的行），在这里构建出的 exe 会被 Windows 以 **Low 完整性**启动，表现为"验证码空白、任何输入框都打不了字、没有 app.log"，很容易被误判成输入法或权限 bug。处理办法：用管理员执行一次 `icacls "Z:\my_work\CYWH" /setintegritylevel (OI)(CI)Medium /T`，或把产物建到工作区外：

```powershell
$env:CARGO_TARGET_DIR = 'Z:\my_work\temp\cywh-target'
cargo build   # 产物在 cywh-target\debug\CYWH.exe
```

详见 `docs/PITFALLS.md`「双击能开窗口，但验证码空白、所有输入框打不了字」。

**编译前不需要关掉正在运行的程序**：用户跑的安装版/便携版和 `target\release\CYWH.exe` 是两个文件，互不影响。
只有编译时真的报 `拒绝访问。 (os error 5)`，才说明有个实例正在运行这份编译产物，这时只关那一个：

```powershell
(Get-Process CYWH -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq (Resolve-Path "target\release\CYWH.exe").Path }) |
    Stop-Process -Force
```
界面要肉眼确认时，用现成的截图脚本（先启动程序）：

```powershell
Start-Process target\debug\CYWH.exe
Start-Sleep -Seconds 5
& Z:\my_work\temp\shot.ps1 -ProcessName CYWH -OutFile Z:\my_work\temp\check.png
```

程序内置了一些调试开关，方便直接看某个界面状态：`--show-login`（登录面板）、`--picker`（年月面板）、`--toast`（气泡）、`--progress`、`--sync`、`--range`、`--notice`（提示框）、`--fake`（假数据）。

## 红线

1. **密码一个字符都不许动。** 不做过滤、不做 trim、不做大小写转换。`sanitize_login_field` 里密码分支必须原样返回，`tests::密码不许被改写` 就是守这条的。曾经因为"挡中文输入法"把密码里的空格和全角符号静默丢掉，导致同事改完密码后怎么都登不上——这类"好心的清洗"绝对不要再加回来。
2. **用户只问"为什么"时，不要改代码。** 先答清楚原因，等明确指示再动手。
3. **没验证过不许说"修好了"。** 至少给出一种证据：单元测试、截图、日志、或明确的复现步骤对比。合成鼠标点击和 `SendKeys` 在这个环境下不可靠，验证不了就如实说"需要你手动确认"，不要编。
4. **不要改统计口径。** 月均工时是"有效打卡工时 ÷ 有效出勤天数"，整天请假分子分母都不计；和 HR 报表的零点几小时差异是刻意的。奉献工时按 8 小时基准累加差值。出差日只加工资天数（有没有打卡都算 1 天），当天工时不进奉献、也不进月均，`tests::出差日只加工资天数不进奉献和月均` 守着这条。
5. **不要把密码、令牌写进日志。** 日志只允许写工号、密码长度、验证码这类不敏感信息。
6. **不要提交 `target/` 和 `dist/`。** `.gitignore` 已经挡住，别用 `git add -f` 绕过。

## 代码地图

| 位置 | 职责 | 改动注意 |
| --- | --- | --- |
| `src/main.rs` | 入口、所有界面回调、`AppState`、同步与渲染、测试模块 | 大文件，改回调前先搜对应的 `on_*` 名字 |
| `src/api.rs` | HTTP 封装（走 curl）、签名、登录、月度考勤、请假 | 签名算法和 401 处理不要随手改，见 `docs/PITFALLS.md` |
| `src/compute.rs` | 工时计算、时间解析、月统计 | 统计口径的唯一权威，改公式要用户同意 |
| `src/excel.rs` | 导入导出 | 工作表名就是 `YYYY-MM`，导入靠它推年份 |
| `src/store.rs` | 本地文件读写 | 路径常量集中在 `home()` |
| `ui/app-window.slint` | 主界面 | 单文件 1400+ 行，按注释分段找 |
| `ui/theme.slint` | 配色、`AppButton`、`Cell`、`Field`、`KeyField` 等通用件 | 通用件改动会波及全界面 |
| `packaging/installer.iss` | Inno Setup 安装包脚本 | 改了安装目录策略或快捷方式要同步 README |

正式版数据在 `%LOCALAPPDATA%\工时工具\`，调试版独立使用 `%LOCALAPPDATA%\工时工具-debug\`。其中 `session.json` 含令牌，不要打印内容；验证码和登录请求的临时文件按进程隔离。

## 界面约定

- 文案用中文，和现有措辞保持一致（例如「同步本月」「选定范围同步」「工资天数修正」）。
- 新控件优先复用 `ui/theme.slint` 里已有的组件，不要为一个小按钮另起一套样式。
- 输入框一律用原生 `TextInput`（它会启用系统输入法，这是有意为之）。不要再用自绘的 `FocusScope` 假输入框——`KeyField` / `KeyBox` 是那套方案的遗留物，只在历史代码里出现，**不要仿照它们写新的**。
- 动效风格：悬停时底色、描边、轻微放大、阴影，`140ms` 左右；不要加位移和旋转。
- 改完 `.slint` 必须编译一次，Slint 的报错位置有时指向文件开头，实际错误在中间，看错误行号而不是第一条消息。

## 自动更新

- 更新源是 GitHub Releases：`src/update.rs` 查 `releases/latest`，安装包附件名是 `cywh-install-<版本>.exe`，客户端按 `cywh-install` 前缀加 `.exe` 后缀匹配，同时兼容早期的 `cywh-install.exe`。发布时只传带版本号的那个安装包即可。
- 版本比较只看 `major.minor.patch`，忽略标签的 `v` 前缀；`Cargo.toml` 的版本必须和最新 Release 的 tag 对得上，否则会反复提示更新。
- 下载到当前构建独立数据目录的 `update\` 后自动拉起安装包并退出；关闭旧进程和覆盖文件由安装程序负责，应用侧不要自己替换 exe。
- 请求统一带 `--http1.1 --ssl-no-revoke` 并重试三次，这台机器上系统 curl 偶发 schannel 握手失败，去掉之后后台检查会随机失败。
- 界面验证用的调试开关：`--update-ui`（伪装有更新）、`--downloading`（伪装下载到 42%）、`--pressed-ui`（强制按钮按下态）、`--check-now`（启动即检查一次）、`--fake-update-file=路径`（把更新地址指到本地安装包，用来验证下载和拉起安装程序）。

## 接口约定

- 所有请求走系统 `curl`，参数签名是 `md5(按 key 排序后的 JSON + secret)` 再转大写，实现见 `src/api.rs` 的 `sign`。
- 401 / 403 / 空响应统一按"登录态失效"处理（`NEED_LOGIN`），不要重试，直接弹登录面板。
- 网络错误重试三次，间隔递增；范围同步时把失败月份名字汇总到状态栏。

## 更新日志

`CHANGELOG.md` 按 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 组织，版本号遵循语义化版本。

- 用户能感知的变更才写：新功能、行为调整、缺陷修复、移除、安全修补。纯重构、格式化、依赖升级不写，除非改变了行为。
- 条目不写「杂项」「若干优化」这类含糊说法，要能看懂改了什么、影响是谁。
- 分类只用六个：新增、变更、修复、移除、废弃、安全。没有内容的分类不要留空标题。
- 日常改动写进「未发布」；发版时把「未发布」改成 `[X.Y.Z] - YYYY-MM-DD`，文末补对比链接，再新开一个空的「未发布」。
- 版本号按语义化版本：修 bug 升补丁位，加功能升次版本位，破坏兼容升主版本位。本项目是桌面程序，用户可见的行为变化都算次版本或补丁。
- 发布到 GitHub 的 Release 正文可以直接摘 CHANGELOG 对应小节，不要另写一套措辞。

## 发版清单

1. 三处版本号同步：`Cargo.toml` 的 `version`、`build.rs` 的 `ProductVersion` / `FileVersion` 字符串、`build.rs` 两个 `set_version_info` 的数字（2.2.1 对应 `0x0002_0002_0001_0000`）。
2. 改 `CHANGELOG.md`：把「未发布」改成 `[X.Y.Z] - YYYY-MM-DD`，文末补该版本的链接，并新开一个空的「未发布」。
3. 跑 `powershell -ExecutionPolicy Bypass -File packaging\build-release.ps1`：它会跑测试、编译 release、用 Inno Setup 打 `dist\cywh-install-X.Y.Z.exe`，再打便携包和源码包。脚本不会主动结束任何程序；只有链接被编译产物自身占用（os error 5）时才关掉那个实例后重试。
4. `git commit` + `git tag -a vX.Y.Z`，推 `main` 和标签。
5. 在 GitHub 上发 Release，正文直接摘 CHANGELOG 对应小节，附件传 `cywh-install-X.Y.Z.exe`、`CYWH-vX.Y.Z.zip`、`cywh-source-vX.Y.Z.zip` 三个（资产名用 ASCII 更稳）。

安装包依赖 Inno Setup 6，编译器默认在 `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`；
中文界面用 `packaging\ChineseSimplified.isl`（从 Inno Setup 官方仓库取得，随仓库提交）。

## 已知未决


- 范围同步是"每月一个线程、最多四个"，没有进度回传以外的取消机制。
- `src/ime.rs` 是输入法隔离的遗留模块，当前界面用不上，但注册在 `main.rs` 里；删除前先确认没有别的地方引用。
