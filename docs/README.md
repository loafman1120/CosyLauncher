# CosyLauncher 文档

项目采用 **Rust 2024 + GPUI + Tokio**，首版同步支持 Windows、macOS 和 Linux。

| 文档 | 适用场景 |
| --- | --- |
| [核心库使用说明](../crates/launcher-core/README.md) | 查阅账号登录、游戏安装、启动和整合包导入流程，以及与 HMCL 的兼容性差异 |
| [项目架构](architecture.md) | 确定代码归属、依赖方向、后台任务和数据边界，查看首个验证用例与三端验证计划 |
| [技术选型与依赖](tech-stack.md) | 查询首批依赖、按功能引入的库、兼容性待验证项及开发工具 |
| [UI 规范入口](ui/README.md) | 查阅页面参考、已观察状态与待确认范围。现有 PCL2 资料尚未定为最终设计 |
| [项目协作规则](../AGENTS.md) | 查阅 Rust 开发、HMCL 只读参考、UI 确认流程及提交前检查 |

工作区包含核心库 `launcher-core` 和桌面应用 `desktop`。核心库独立于 GPUI，桌面应用负责管理 Tokio 运行时。依赖版本以各成员的 `Cargo.toml` 和工作区根目录的 `Cargo.lock` 为准。
