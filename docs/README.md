# CosyLauncher 文档

在工作区根目录运行 `cargo run --locked -p desktop` 启动桌面版。

## 配置与排查

- [Microsoft 登录](microsoft-setup.md) · 添加和切换账号、配置客户端 ID、排查授权失败。
- [Java 版本选择](java.md) · 核对游戏和加载器要求，排查找不到合适运行时的问题。
- [日志位置](logging.md) · 查找启动器日志和游戏会话输出。

## 开发

- [项目架构](architecture.md) · 桌面端与核心库的职责、任务和数据边界。
- [核心库使用说明](../crates/launcher-core/README.md) · 安装、启动、整合包导入及与 HMCL 的兼容性差异。
- [待办与验证](core-gap-analysis.md) · 按优先级整理的功能缺口和跨平台验证项。
- [UI 规范入口](ui/README.md) · PCL2 页面参考与待确认范围。最终设计尚待确认。
- [协作规则](../AGENTS.md) · Rust 开发、HMCL 参考、UI 确认和提交前检查。
