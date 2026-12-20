# CosyLauncher 文档

项目采用 **Rust 2024 + GPUI + Tokio**，首版同步支持 Windows、macOS 和 Linux。

| 文档 | 适用场景 |
| --- | --- |
| [核心库使用说明](../crates/launcher-core/README.md) | 查阅账号登录、游戏安装、启动和整合包导入流程，以及与 HMCL 的兼容性差异 |
| [日志落盘](logging.md) | 查看启动器运行日志和游戏会话输出的保存位置及当前限制 |
| [项目架构](architecture.md) | 确定代码归属、依赖方向、后台任务和数据边界，查看首个验证用例与三端验证计划 |
| [技术选型与依赖](tech-stack.md) | 查询首批依赖、按功能引入的库、兼容性待验证项及开发工具 |
| [国际化架构调查与设计](i18n-design.md) | 查看当前 i18n 现状、Fluent 方案、语言回退、迁移和验收设计 |
| [Rust 下载功能调查](download-investigation.md) | 对照 HMCL 下载语义，比较 Rust 下载库并规划实现分层 |
| [CosyLauncher 与 HMCLCore 功能差距](core-gap-analysis.md) | 查看已覆盖能力、未完成模块、参考实现和实现优先级 |
| [正版登录配置](microsoft-setup.md) | 注册 Microsoft 应用、确认 Minecraft API 权限、运行和验证 |
| [正版账号调查与实现方案](premium-account-investigation.md) | 对照 HMCL 和 Rust 认证库，说明 Microsoft、Xbox、Minecraft Profile 与启动接入 |
| [UI 规范入口](ui/README.md) | 查阅页面参考、已观察状态与待确认范围。现有 PCL2 资料尚未定为最终设计 |
| [项目协作规则](../AGENTS.md) | 查阅 Rust 开发、HMCL 只读参考、UI 确认流程及提交前检查 |

工作区包含核心库 `launcher-core` 和桌面应用 `desktop`。核心库独立于 GPUI，桌面应用负责管理 Tokio 运行时。依赖版本以各成员的 `Cargo.toml` 和工作区根目录的 `Cargo.lock` 为准。
