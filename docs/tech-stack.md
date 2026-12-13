# CosyLauncher 技术选型与依赖

[文档首页](README.md) · [项目架构](architecture.md)

2026-12-13 已确认采用 Rust 2024、[GPUI](https://gpui.rs/) 和 [Tokio](https://docs.rs/tokio/)。下列依赖按功能引入，只启用实际使用的特性。选型确认不代表已安装或完成三端验证。

## 首批依赖

| 工作区成员 | 运行依赖 | 开发依赖 |
| --- | --- | --- |
| crates/launcher-core | serde、serde_json、thiserror | tempfile |
| apps/desktop | launcher-core、gpui、gpui_platform、tokio、tracing、tracing-subscriber | 暂无 |

核心库先实现只读扫描，用 serde 解析 JSON，thiserror 定义具体错误，tempfile 隔离测试目录。桌面入口初始化 GPUI、Tokio 和结构化日志。等高长列表优先使用 uniform_list，变高列表验证 list。

### GPUI 版本兼容性

已核对注册表声明，gpui_platform 0.3.0 精确依赖 gpui 0.3.0，作为首轮构建组合。第三方 gpui-component 0.13.0 依赖 gpui-pre 0.3.16。暂缓引入组件库，先核对类型兼容性、依赖来源及三端构建结果。

## 按功能引入

| 功能 | 库或模块 | 用途与引入条件 |
| --- | --- | --- |
| 应用诊断 | anyhow、tracing-appender | 按需在应用入口补充错误上下文、轮转日志，核心保留类型化错误 |
| 下载 | reqwest、url、tokio-util | 通过 reqwest 启用 rustls，处理 HTTP 请求、地址和任务取消。并发、超时、重试等待和通信优先用 Tokio |
| 文件校验 | sha1、sha2、hex、tempfile | 按清单校验摘要，SHA-1 仅用于兼容既有资源。下载落盘需要时将 tempfile 加入运行依赖 |
| Java 与系统 | tokio::process、sysinfo、regex | 异步管理进程、读取系统内存、识别 Java 版本和系统规则。tokio::process 属于 Tokio |
| 游戏与 Mod | zip、toml、flate2、fastnbt | 按格式读取 JAR、ZIP、加载器元数据、Gzip 和 NBT |
| 文件与资源 | walkdir、notify、image、uuid | 递归扫描、目录变更监听、图标与皮肤处理、玩家及实例标识 |
| 账号 | oauth2、open、keyring | 浏览器授权和系统凭据存储。独立账号模块协调 Microsoft、Xbox Live 和 Minecraft 服务，验证三端凭据后端 |
| 敏感数据 | secrecy、zeroize | 限制敏感值暴露并清理受控内存 |
| 桌面集成 | directories、rfd、rust-embed | 定位配置与缓存目录，按需嵌入资源。GPUI 的对话框能力不足时再引入 rfd |
| 国际化 | fluent-bundle、unic-langid | 多语言消息与语言标识 |
| 资源索引与缓存 | rusqlite、moka | 初期使用文件系统。测量确认索引或内存缓存需求后分别评估 |

Minecraft 版本号、Maven 版本比较、版本继承和启动参数由核心库按各自规则处理。通用 semver 无法覆盖全部格式。涉及兼容性的行为按[协作规则](../AGENTS.md)核对 HMCLCore 实现和测试。

## 测试与工程工具

| 类型 | 选型 | 用途 |
| --- | --- | --- |
| 测试依赖 | tempfile、wiremock | 隔离文件系统，模拟网络超时与失败 |
| 补充测试 | proptest、insta | 验证解析边界及复杂输出快照。关键行为优先使用明确断言 |
| 性能基准 | criterion | 在 release 优化下衡量解析和扫描性能 |
| 可选命令行工具 | cargo-nextest、cargo-deny、cargo-machete | 加速测试、检查依赖许可与安全公告、发现未使用依赖 |

工程建立后，提交 Rust 改动前执行[项目规定的 Cargo 检查](../AGENTS.md)。可选工具不替代这些检查。
