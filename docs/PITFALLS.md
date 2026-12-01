# 踩过的坑

这个仓库里真实踩过、并且花过时间的坑。写成"症状 → 原因 → 处理"，方便下次直接对号入座。
`AGENTS.md` 里要求改界面或输入相关代码前先看这一份。

---

## 一、Slint 布局

### 文字飘到角落 / 表格被挤变形
给 `Text` 只写 `x`/`y` 不写 `width`/`height`，它不会自动填满父容器，会缩成内容大小并贴在左上角。

**处理**：要么显式给宽高，要么放进布局让它自己算。表格里不要用绝对定位硬摆。

### 布局里的元素"不跟着拉伸"
`alignment: start` 会让布局项按内容大小排列，从而失去拉伸行为。想在 `VerticalLayout`/`HorizontalLayout` 里让某一项占满剩余空间，用 `vertical-stretch: 1` / `horizontal-stretch: 1`，不要指望 `alignment`。

### 绑定循环 `The binding for the property 'width' is part of a binding loop`
在布局的子项上再写 `width: parent.width`、`height: parent.height`，会和布局自身计算的尺寸打架。

**处理**：布局负责尺寸，子项不要重复绑定。确实需要留白就加 padding 或包一层 `Rectangle`。

### 嵌在 `if` 里的元素，外面引用不到它的 id
`if condition: Foo { id: bar; }` 里的 `bar` 在外面不可见，引用会报"找不到"。

**处理**：需要从外部访问就写成 `Foo { visible: condition; }`。

### `GridLayout` 里元素叠在一起
漏写 `row` / `col`。网格不会按声明顺序自动换行。

```slint
row: floor((m - 1) / 4);
col: Math.mod(m - 1, 4);
```

### 属性名 `center` 编译报错
`center` 会遮蔽同名枚举值。**处理**：属性改名 `centered`，对齐用全名 `TextVerticalAlignment.center`。

---

## 二、Slint 事件与鼠标

### `mouse-x` 在 `clicked` 里读回 0
`TouchArea.mouse-x` 只在指针事件处理期间有效，`clicked` 回调里经常是 0，拿来做点击定位会永远算出下标 0。

**处理**：在 `moved` 或 `pointer-event` 的 `down` 分支里先把横坐标记到自己的属性里，`clicked` 里用记下来的值。

### `pointer-event` 拿不到坐标
`PointerEvent` 只有 `button` / `kind` / `modifiers` / `touch_finger_id`，没有坐标字段（1.19 验证过）。

### `TextInput` 没有 `has-hover`
写 `ym-input.has-hover` 直接编译失败：`Element 'TextInput' does not have a property 'has-hover'`。它只有 `has-focus`。

### `TextInput` 会把鼠标移动事件吃掉
`TextInput::input_event` 对 `MouseEvent::Moved` 返回 `EventAccepted`，因此**放在它下面的 `TouchArea` 永远收不到悬停**。想要"整块区域都有悬停效果"，悬停层必须放在输入框上面。

### 上面那条和"原生光标"冲突，怎么解
悬停层在输入框上面就会抢走点击，只能调 `focus()`，而程序化聚焦不会移动光标（停在 0）。

**处理**：悬停层加 `enabled: !input.has-focus;`。
未聚焦时它负责悬停和点击聚焦；一旦聚焦就自动让位，点击落到原生输入框上，光标位置才正确。

### 浮层被"点空白收起"的遮罩盖住
遮罩（铺满窗口的 `TouchArea`）声明在浮层**之后**，就会盖住浮层，点面板里任何地方都变成关闭面板。

**处理**：遮罩声明在浮层之前；浮层自己再铺一层 `TouchArea` 吸收内部空白点击，否则点在面板留白处会穿到遮罩上。

---

## 三、Slint 文本输入

### 光标位置属性不能赋值
`cursor-position-byte-offset` / `anchor-position-byte-offset` 是 `out` 属性，`.slint` 里赋值报 `Assignment on an 'out' property`。

**处理**：用公开函数 `set-selection-offsets(anchor, focus)`，两个参数传同一个值就是移动光标；传一个超大值会被自动夹到文本末尾。点进年月胶囊时把光标放到末尾就是这么做的。

### 没有字符串截取函数
Slint 的字符串只有 `is-empty`、大小写转换等少数内建函数，没有 `length()`、`substr()`。想"量光标前面那段文字的宽度"这条路走不通。

### 量文字宽度用错了属性
`Text.width` 是布局分配的宽度，不是文字本身宽度。量出来会偏小（例如 13px 字号量出 6.5px 字宽），光标和文字就对不上。

**处理**：用 `preferred-width`。固定十字符标尺再除以十，比乘下标乘固定字宽可靠。

### 重复绑定/重复动画
同一个属性写两遍报 `Duplicated property binding`，同一个属性两条 `animate` 报 `Duplicated animation`。批量改样式时容易踩。

---

## 四、输入法

### Slint 什么时候开输入法
只有**可编辑**的 `TextInput` 获得焦点时才发 `InputMethodRequest::Enable`（`i-slint-core/src/items/text.rs` 里判断 `read_only()`）。所以自绘的 `FocusScope` 天然不会唤起输入法。

### 自绘输入框的代价
不唤起输入法的同时，也失去了：原生光标、选区、方向键、点击定位、复制粘贴。这几样都要自己实现，而且上面提到的"拿不到点击坐标"会让点击定位直接做不成。**结论：用原生 `TextInput`，接受输入法。**

### Windows IMM32 走不通
用户的输入法是 TSF 架构，窗口没有 IMM 上下文：`ImmGetContext` 返回 0，`ImmAssociateContextEx` 返回 0。`src/ime.rs` 就是这条死路的遗留。

---

## 五、登录与接口

### 401 但响应体是空的
最早的代码只看 body 是否为空，把"令牌过期"当成"网络错误"，于是不停重试、界面不弹登录。

**处理**：curl 加 `-w "\n__HTTP__%{http_code}"` 取状态码，401/403/空 body 统一判为登录态失效，不重试，直接弹登录面板。

### 验证码永远不对
验证码有时效，面板开着一两分钟再提交必然失败；失败后不换图，用户会一直用过期的那张。

**处理**：登录失败后立刻刷新验证码。

### 密码被"清洗"导致登不上
曾经的实现对密码做 `is_ascii_graphic()` 过滤，把空格、中文、全角符号静默丢掉，提交前还再过滤一次。用户改完密码后（新密码含这类字符）怎么输都登不上，界面上还看不出问题。

**处理**：密码原样透传，不做任何处理；账号只去空白和控制字符；验证码保留字母数字。见 `AGENTS.md` 红线第 1 条和 `tests::密码不许被改写`。

### 签名算法
`md5(按 key 排序后的 JSON + secret)` 再转大写，放在 `X-Sign` 头里。对方前端改方案就得跟着改，`src/api.rs` 的 `sign` 是唯一入口。

---

## 六、并发与锁

### 界面卡死，窗口在但标题是空的
`set_status` 里持有 `TOASTS` 的锁又调用 `sync_toasts`（它也要拿同一把锁），Mutex 不可重入，主线程直接死锁。

**处理**：锁内只计算数据，出锁以后再去碰 UI。别在持锁期间调用任何会回调 UI 的函数。

### 悬停一个气泡，所有气泡都停住
悬停暂停一开始用了全局布尔。

**处理**：按气泡 id 记录悬停集合，`hover-changed(id, bool)` 逐个维护。

### 进度气泡堆叠
每次同步都推一个新气泡，几次之后满屏都是。**处理**：进度类提示复用同一条，或直接不推（tone 3 的状态直接 return）。

---

## 七、构建与发版

### `拒绝访问。 (os error 5)`
程序还在运行，链接器覆盖不了 exe。**处理**：编译前 `Get-Process gongshi | Stop-Process -Force`。

### `cargo` 不在 PATH
用 `%USERPROFILE%\.cargo\bin\cargo.exe`。

### 版本号要改三处
`Cargo.toml` 的 `version`、`build.rs` 的 `ProductVersion`/`FileVersion` 字符串、`build.rs` 两个 `set_version_info` 数字（2.0.1 → `0x0002_0001_0000_0000`）。漏改第二处的话 exe 属性里还是旧版本。

### `error finalizing incremental compilation session directory`
只是警告，通常无害，重编一次即可。

### git 提示 `LF will be replaced by CRLF`
Windows 下的正常提示，不影响构建。

---

## 八、自动化验证

### 合成点击、`SendKeys` 不可靠
在这个环境里合成点击经常落空（连"取消"按钮都点不中），`SendKeys` 也进不了输入框。

**处理**：
- 能用 `mouse_event` + `SetCursorPos` 的，先 `SetForegroundWindow`，并给足延时；
- 截图后用 `System.Drawing` 裁到具体区域放大看，甚至扫描像素（例如找光标那一列）；
- 拿不到证据就明确说"需要你手动确认"，不要声称已验证。

### 截图脚本
`Z:\my_work\temp\shot.ps1 -ProcessName <进程名> -OutFile <路径>`，默认进程名 `gongshi`，打包后的 exe 进程名是 `工时工具`。

---

## 九、口径相关的历史争议

### 月均工时和 HR 报表不一样
我们是"有效打卡工时 ÷ 有效出勤天数"，整天请假不计入分子也不计入分母；系统是"总工时 ÷ 应出勤天数"，整天请假按 8 小时算。差零点几小时是正常的，**不要为了对齐报表去改公式**。

### 出差（trip）分支
最早的 HTML 版根本没有出差概念：备注是手填自由文本，只认「加班」和「请假」两类，写了「出差」也走普通工作日分支，要有打卡才给工资天数，还会进入月均。

新版从审批记录自动识别（`vacType_dictText` 含「出差」），口径已经和用户定稿：

- 不管当天有没有打卡，工资天数都算 1 天；
- 当天的工时不进奉献工时；
- 当天的工时也不进月均工时（分子分母都不计）。

历史上这里出过偏差：曾经写成 `dedication += max(0, 打卡工时 - 8)`，让出差日的工时混进了奉献。现在 `tests::出差日只加工资天数不进奉献和月均` 守着，改这个分支前先看它为什么这么断言。

另一个易混点：普通出勤日的奉献是 `raw - 8`，允许为负（早退会拉低总数）；出差日则完全不参与，二者不要写成一样。
