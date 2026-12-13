# CosyLauncher AI 协作规则

以下规则适用于整个项目。

## Rust 开发

- 编写、修改、重构或审查 Rust 代码前，先读取并遵循 [rust-best-practices](C:/Users/kangj/.codex/skills/rust-best-practices/SKILL.md)，按任务查阅其中的相关章节。其他机器可从本机 Codex skills 目录查找同名 skill。
- 优先借用数据，避免无意义的克隆。可恢复错误使用 `Result` 和 `?`，生产代码避免 `unwrap()` 和 `expect()`。
- 修改核心行为时，为正常路径、边界条件和失败场景补充相应测试。
- 建立 Cargo 工程后，提交 Rust 改动前在工作区根目录运行以下检查。尚无 `Cargo.lock` 时省略 `--locked`。如有未执行或失败的检查，在交付时说明原因。

  ```sh
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
  cargo test --workspace --all-features --locked
  ```

## 核心逻辑

- 先检查 CosyLauncher 的需求、现有实现和测试。遇到不确定的核心行为时，查阅同级项目 `../HMCL/`，优先从 `../HMCL/HMCLCore/` 查找相关实现和测试。
- 只读参考 HMCL。核对输入、输出、边界条件和错误处理，再用符合本项目约定的 Rust 实现。交付时注明参考的文件或类及关键结论。
- 项目明确要求优先于 HMCL。若参考后仍有会影响用户体验或数据兼容性的歧义，先向用户确认，继续处理不受影响的部分。

## UI

- 开始 UI 工作前，先阅读 [UI 规范入口](docs/ui/README.md) 和其中列出的相关文档。布局、视觉、文案、交互及各种状态必须遵循用户整理并确认的规范。
- 文档未完成、缺失或互相冲突时，暂停受影响的 UI 实现并确认缺口。不得自行补写设计决定或套用 HMCL 的界面。
- 未受影响的核心逻辑和测试可以继续开发，保持核心逻辑独立于具体 UI 框架。
