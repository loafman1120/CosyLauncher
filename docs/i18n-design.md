# CosyLauncher 国际化架构调查与设计

[文档首页](README.md) · [项目架构](architecture.md) · [技术选型](tech-stack.md)

状态：设计提案

## 1. 结论摘要

当前项目处于“预留选型、尚未实现”的状态。技术栈文档列出了 `fluent-bundle` 和 `unic-langid`，但 Cargo 清单、锁文件、源码和资源目录中都没有实际依赖、locale 类型、翻译资源或语言切换逻辑。desktop 是唯一承载用户可见文案的边界，`launcher-core` 不应依赖 UI 文案或语言运行时。

建议首版采用以下架构：

- 仅在 `apps/desktop` 引入 `fluent-bundle`、`unic-langid` 和资源嵌入方案。
- 使用 Fluent FTL 作为编译进应用的消息资源，消息 ID 使用稳定的点分层级名称。
- 用一个 GPUI 线程内的 `I18n` 状态持有当前语言、候选回退链和 bundle。切换语言后替换 bundle 并 `cx.notify()`，让所有页面在下一次 render 中重新取文案。
- `launcher-core` 只返回类型化错误、枚举和数据。desktop 在展示边界把它们映射为消息 ID 和参数。
- 首发提供 `zh-Hans` 和 `en`。中文简体是默认内置回退，英语是完整的第二语言。其他语言可以只增加资源文件，不改业务代码。
- 只把应用自己生成的 UI 文案放入翻译资源。Minecraft 版本号、Mod 名称、路径、服务器返回内容、账号昵称等动态文本保持原文。

## 2. 现状调查

### 2.1 依赖和资源

| 位置 | 观察结果 |
| --- | --- |
| `Cargo.toml` | 工作区只有 `launcher-core` 和 `desktop`，没有 i18n crate |
| `apps/desktop/Cargo.toml` | 没有 `fluent-bundle`、`unic-langid`、`rust-embed` 或等价依赖 |
| `Cargo.lock` | 未发现 Fluent 或 unic-langid 包 |
| `apps/desktop/src` | 没有 `i18n`、`locale`、语言资源目录或 locale 状态 |
| `docs/tech-stack.md` | 只在“按功能引入”表中预留 Fluent 与 unic-langid |
| 配置持久化 | 当前没有已定义的语言设置字段和迁移版本 |

### 2.2 文案分布

可见文案直接写在 GPUI 构建表达式和状态更新中，主要分布在：

- `ui.rs`、`ui/launch.rs`、`ui/placeholders.rs`：导航、侧栏、设置和占位页面。
- `ui/vanilla.rs`、`ui/community.rs`：下载、安装、资源状态和失败提示。
- `ui/login.rs`、`ui/session.rs`：登录流程和启动流程状态。
- `catalog.rs`：目录扫描状态文案。
- `main.rs`：启动日志和窗口标题。
- `widgets.rs`、`ui/input.rs` 等公共组件把标签参数限制成 `&'static str`，这会阻止运行时切换语言。

典型问题包括：

1. 文案和业务状态混在一起。例如 `catalog.rs` 的 `State` 分支直接返回中文 `String`。
2. 错误展示函数返回 `&'static str`，无法传递参数或在切换语言后重绘。
3. `format!` 在 UI 代码中拼接句子，词序无法适配其他语言。
4. 语言、字号和字体回退没有状态模型。当前 Windows 直接指定 `Microsoft YaHei UI`，其他平台没有等价策略。
5. 测试主要断言页面状态，没有消息 ID、回退和参数校验测试。

### 2.3 UI 约束

`docs/ui/README.md` 说明最终 CosyLauncher 设计仍待确认，当前截图只作为 PCL2 参考。i18n 设计不会替 UI 规范补充布局决策，但实现必须为更长的翻译保留空间。导航标签、按钮、状态提示和错误卡片不能依赖中文字符串长度。中文输入法预编辑、字体回退和跨屏缩放已经列入三端验证计划，应把语言切换纳入同一轮验证。

## 3. HMCL 参考结论

本次只读参考 `../HMCL/HMCLCore` 以及桌面层 i18n 实现，关键文件如下：

- `HMCLCore/src/main/java/org/jackhuang/hmcl/util/i18n/LocaleUtils.java`
- `HMCLCore/src/main/java/org/jackhuang/hmcl/util/i18n/LocalizedText.java`
- `HMCLCore/src/main/java/org/jackhuang/hmcl/util/i18n/DefaultResourceBundleControl.java`
- `HMCL/src/main/java/org/jackhuang/hmcl/util/i18n/I18n.java`
- `HMCL/src/main/resources/assets/lang/I18N*.properties`
- `HMCLCore/src/test/java/org/jackhuang/hmcl/util/i18n/LocaleUtilsTest.java`

适合借鉴的结论：

- locale 应按 BCP 47 语言标签处理，而不是用散落的布尔值判断“中文/英文”。
- HMCL 为语言、脚本、地区建立候选列表，并将缺失消息回退到默认语言。中文的 `Hans`/`Hant` 推断和 `zh-CN` 回退有对应测试。
- `LocalizedText` 适合描述来自 JSON 的“同一数据带多种语言值”。它支持纯字符串和语言键对象，并在候选列表中选择最佳值。
- 资源 bundle 和业务数据应分离。CosyLauncher 的静态 UI 消息使用 FTL，未来社区资源的多语言字段才考虑类似 `LocalizedText` 的数据结构。

不直接照搬的部分：

- HMCL 的 Java `ResourceBundle`、CSV 语言别名和大量语言兼容逻辑超出首版需求。
- CosyLauncher 首版不需要在 `launcher-core` 中解析多语言 JSON，也不应将本地化字符串塞进核心错误类型。
- Fluent 已经提供消息变量、选择器和格式化能力，静态 UI 文案不需要自行拼接或维护 properties 解析器。

## 4. 目标与非目标

### 目标

- 所有由应用控制的可见文案有稳定消息 ID。
- 语言标签、回退顺序和缺失消息行为可测试。
- 运行时切换语言，当前页面不重启窗口即可刷新。
- 错误、进度和数量文案支持命名参数与复数选择。
- 资源打包后可在 Windows、macOS、Linux 一致读取。
- 翻译缺失时仍显示可理解文本，并在日志中记录诊断信息。

### 非目标

- 首版在线下载或热更新翻译包。
- 将 Minecraft、Modrinth、CurseForge 或用户服务器返回的自然语言重新翻译。
- 在 `launcher-core` 中引入 GPUI、Fluent 或操作系统 locale API。
- 首版支持 RTL 布局。消息层保留方向字段的扩展点，真正支持 RTL 前需补 UI 规范与布局验证。

## 5. 设计

### 5.1 模块位置与依赖

首版不新增公共 crate，目录建议如下：

```text
apps/desktop/
├── assets/i18n/
│   ├── en.ftl
│   └── zh-Hans.ftl
└── src/
    └── i18n/
        ├── mod.rs
        ├── locale.rs
        ├── messages.rs
        └── error.rs
```

`desktop::i18n` 依赖 Fluent、语言标识和资源嵌入。`launcher-core` 继续只输出数据和类型化错误，依赖方向保持 `desktop → launcher-core`。

资源可用 `rust-embed` 嵌入。这样发布包不需要依赖当前工作目录，也避免安装后找不到语言文件。开发期资源变更需要重新构建，这是首版可接受的限制。未来若需要社区翻译或在线更新，再设计受校验的外部资源目录和版本协议。

### 5.2 消息资源格式

使用 Fluent FTL，每个 ID 描述一个完整语义。不要在 Rust 中拼接句子。

```ftl
nav-home = 启动
nav-downloads = 下载

catalog-loading = 正在查找游戏版本…
catalog-issues = 扫描发现 { $count } 个问题，部分版本可能无法显示

login-http-failed = 登录请求失败，请检查网络后重试
session-java-missing = 未找到 Java { $major }
```

英文资源必须与简体中文资源共享 ID。参数名和选择器结构属于接口，修改时应通过资源校验测试。品牌名、Minecraft、Modrinth 等专有名词按产品约定保留，不为了翻译而改写。

### 5.3 Locale 模型

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppLocale {
    ZhHans,
    En,
}

impl AppLocale {
    pub fn language_tag(self) -> LanguageIdentifier;
    pub fn display_name(self) -> &'static str;
}
```

实现上可使用 `unic_langid::LanguageIdentifier` 作为内部规范值，语言选择设置只保存规范化后的 BCP 47 标签，例如 `zh-Hans` 和 `en`。不要把操作系统返回的任意字符串直接作为资源文件名。

初始语言选择顺序：

1. 用户持久化设置 `language`，且值在支持列表中。
2. 操作系统 locale 的语言和脚本匹配支持列表。
3. `zh-Hans`。

首版候选规则足够简单：完整标签 → 语言和脚本 → `zh-Hans`。如果以后增加地区差异或更多语言，应把 HMCL 风格的候选链独立成纯函数并补测试，而不是在渲染代码中增加特例。

### 5.4 I18n 服务

`I18n` 只在 GPUI 状态线程使用，避免让 Fluent bundle 跨线程共享。建议提供以下能力：

```rust
pub struct I18n {
    locale: AppLocale,
    supported: Vec<AppLocale>,
    // 当前 locale 的 bundle，缺失消息由 fallback bundle 补齐
}

impl I18n {
    pub fn locale(&self) -> AppLocale;
    pub fn set_locale(&mut self, locale: AppLocale) -> Result<(), I18nError>;
    pub fn text(&self, id: MessageId) -> String;
    pub fn text_args(&self, id: MessageId, args: FluentArgs) -> String;
}
```

`MessageId` 可以先用模块化常量或小型枚举集中管理，禁止在业务代码中到处散落任意字符串。首版推荐枚举只覆盖应用自有消息，转换到 Fluent ID 的映射集中在 `messages.rs`。`text` 在资源缺失时返回明确的 fallback 文本，并通过 `tracing::warn!` 记录 ID。生产路径不应 `unwrap()` 或因翻译缺失崩溃。

GPUI 集成方式：

- `Launcher` 增加 `i18n: I18n` 字段，在 `new/start` 时初始化。
- render 和页面构造函数通过 `&I18n` 取 `String`，公共 widget 的标签参数改为 `impl Into<SharedString>` 或拥有值的 `String`，不能继续限定 `&'static str`。
- 设置页面选择语言时调用 `set_locale`，保存配置，触发 `cx.notify()`。
- 窗口标题、导航、按钮和错误卡片都在 render 中重新取消息，不缓存已经格式化的本地化文本。动态数据可以缓存，文案不要缓存。

### 5.5 错误与状态边界

核心错误保持语言无关。例如 `Error::Http`、`Error::Missing`、`Error::AuthForbidden` 继续携带结构化原因。desktop 的映射函数返回消息描述，而不是 `&'static str`：

```rust
struct LocalizedMessage {
    id: MessageId,
    args: FluentArgs,
}

fn describe(error: &launcher_core::Error) -> LocalizedMessage;
```

渲染时再调用 `i18n.text_args(message.id, message.args)`. 这样同一个错误可在语言切换后重新显示，且路径、版本号、退出码等参数不会被翻译层吞掉。日志使用英文稳定事件名和结构化字段，不把面向用户的翻译文案写入日志作为机器接口。

状态也应保存为枚举和数据，例如 `CatalogState::Loading`、`CatalogState::Issues { count }`，而不是保存已经翻译的 `String`。这会同时修复切换语言后旧状态仍显示旧语言的问题。

### 5.6 持久化

在桌面配置中增加可选字段：

```json
{
  "schema_version": 1,
  "language": "en"
}
```

缺失字段表示跟随系统。未知或格式非法的值记录警告并回退，不阻止启动。保存语言设置时只写规范标签。该字段应沿用现有配置的版本迁移机制，不能把 locale 写入账号凭据或游戏实例文件。

### 5.7 字体、方向和布局

i18n 服务只提供语言和消息，不擅自决定 UI 设计。字体策略应由 desktop 的主题层统一处理：优先平台 UI 字体，再提供覆盖 CJK 的回退字体。当前仅 Windows 指定 `Microsoft YaHei UI`，macOS 和 Linux 需要在三端验证中确认可用字体与 fallback。

首版只验证 LTR。设计中保留 `TextDirection` 查询点，未来添加阿拉伯语等 RTL 语言前，需先更新 `docs/ui` 规范并验证侧栏、返回按钮、进度条、窗口控制和文本对齐，不通过简单字符串替换强行支持 RTL。

## 6. 迁移顺序

1. 引入依赖和 `assets/i18n/{zh-Hans,en}.ftl`，实现 `AppLocale`、回退规则和资源加载。
2. 将 `Launcher` 的 `I18n` 状态接入 GPUI，先替换顶栏、窗口标题和公共 widget 签名。
3. 按页面迁移静态文案，顺序建议为导航和公共组件、启动页、下载页、登录页、设置/更多占位页。
4. 把 `catalog.rs`、`ui/vanilla.rs`、`ui/community.rs`、`ui/login.rs`、`ui/session.rs` 中的状态字符串改为枚举加参数。
5. 在设置页增加语言选择和配置保存。语言切换后检查当前页面、错误卡片、加载状态和按钮是否同时刷新。
6. 完成资源校验、单元测试和三端验证后，禁止新增硬编码用户可见文案。代码审查可用搜索检查中文字符串和 UI literal。

## 7. 测试与验收

### 单元测试

- 规范化 `en-US`、`zh-CN`、`zh-TW` 和未知 locale 的选择结果。
- 用户设置优先于系统 locale，非法设置回退到 `zh-Hans`。
- 每个 `MessageId` 在 `zh-Hans` 和 `en` 都存在。
- Fluent 参数缺失、资源语法错误和未知消息 ID 不会 panic，并产生诊断日志。
- 数量选择器覆盖 0、1 和大于 1 的值。
- 错误映射保留退出码、Java 版本、文件名等参数。
- 语言切换后同一个状态重新渲染为新语言，而不是继续显示旧 `String`。

### 集成与三端验收

- Windows、macOS、Linux release 包均能从嵌入资源加载两种语言。
- 首次启动、配置损坏、未知语言值和资源缺失都能进入主界面。
- 中英文下导航、按钮、错误卡片和长版本名不发生裁切或遮挡。涉及 UI 规范的缺口继续记录在 `docs/ui`，不在 i18n 层自行决定布局。
- 中文输入法预编辑、候选框位置、键盘焦点和跨屏缩放按架构文档计划复测。
- 运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 和 `cargo test --workspace --all-features --locked`。引入依赖或实现代码后必须执行，只有设计文档阶段不改 Rust，因此本次不运行 Cargo 检查。

## 8. 风险与待确认项

- UI 规范尚未确认多语言下的最小宽度、截断和换行规则。实现前需要把长文案状态补进 UI 验收样本。
- GPUI 0.3 与 Fluent 格式化结果转换为 `SharedString` 的具体 API 需要在实现阶段验证，不能根据当前 demo 代码臆测。
- 是否允许用户覆盖翻译、是否需要在线更新资源、首发是否包含繁体中文，当前需求没有决定。首版按内置简体中文和英语设计。
- 如果未来核心库要输出带语言字段的社区元数据，应单独设计类似 HMCL `LocalizedText` 的数据类型和回退测试，不要复用 UI 消息 ID。

## 9. 参考文件

CosyLauncher：

- `apps/desktop/Cargo.toml`
- `apps/desktop/src/ui.rs`
- `apps/desktop/src/widgets.rs`
- `apps/desktop/src/catalog.rs`
- `apps/desktop/src/ui/vanilla.rs`
- `apps/desktop/src/ui/community.rs`
- `apps/desktop/src/ui/login.rs`
- `apps/desktop/src/ui/session.rs`
- `docs/architecture.md`
- `docs/tech-stack.md`
- `docs/ui/README.md`

HMCL：

- `../HMCL/HMCLCore/src/main/java/org/jackhuang/hmcl/util/i18n/LocaleUtils.java`
- `../HMCL/HMCLCore/src/main/java/org/jackhuang/hmcl/util/i18n/LocalizedText.java`
- `../HMCL/HMCLCore/src/main/java/org/jackhuang/hmcl/util/i18n/DefaultResourceBundleControl.java`
- `../HMCL/HMCL/src/main/java/org/jackhuang/hmcl/util/i18n/I18n.java`
- `../HMCL/HMCL/src/main/resources/assets/lang/I18N.properties`
- `../HMCL/HMCL/src/main/resources/assets/lang/I18N_zh_Hans.properties`
- `../HMCL/HMCL/src/main/resources/assets/lang/I18N_de.properties`
