# Java 选择和多发行版管理

## 启动时如何选择

桌面启动和启动计划都调用 `Resolved::java_constraints`。先按继承和补丁顺序确定游戏版本、加载器及最后一个有效的 `javaVersion`。对照 HMCLCore 的 `game/JavaVersionConstraint.java`、`GameJavaVersion.java`、`GameComponentType.java` 和 `JavaVersionConstraintTest.java`，将不能运行的条件和可能有兼容问题的条件分开。

| 游戏版本 | 清单未指定 Java 时的最低主版本 |
| --- | --- |
| 1.13 之前 | 无统一下限，默认优先 8 |
| 1.13 至 1.16.x | 8 |
| 1.17.x | 16 |
| 1.18 至 1.20.4 | 17 |
| 1.20.5 至 26.1 之前 | 21 |
| 26.1 起 | 25 |

从 1.7.10 起，清单声明优先于表中推断。早期 Forge 可能需要 Java 7。旧 LaunchWrapper 和 Linux x64 上的旧版原版有 Java 8 上限，清单明确声明更高版本时取消上限。Cleanroom 不受 Linux 上限限制，1.12.2 的 Cleanroom 0.5.0-alpha 起需要 Java 25，之前需要 21。

`accepts` 检查上下限和本机平台，`warnings` 给出 Forge 推荐主版本、8u51、ModLauncher 补丁冲突及早期 ARM 兼容提示。`select` 依次比较警告数、与推荐主版本的距离、补丁新旧和路径。没有合适的本地 Java 时，桌面沿用缺少 Java 的错误处理，不自动联网下载。旧周快照无声明时按阶段估算，未引入 HMCL 的整套历史别名与客户端哈希库。

## Java 仓库

桌面将 `JavaRepository` 放在系统本地应用数据目录下的 `CosyLauncher/java`。外部 Java Home 记录在 `homes.json`。扫描合并手动登记、环境变量、系统和用户目录、Windows JavaSoft 注册表以及托管安装。路径规范化后去重。登记和取消登记只改变路径记录。卸载限于托管目录中带安装记录且匹配可执行文件的安装。

参考 HMCLCore 的 `java/JavaInfo.java`、`JavaRepository.java`、`download/java/mojang/MojangJavaDownloadTask.java`、`download/java/disco/DiscoJavaDistribution.java` 和 `DiscoFetchJavaListTask.java`。

1. Mojang 用 `mojang_version` 和 `install_mojang`。其他发行版用 `Installer::disco_candidates` 查询 [Foojay Disco v3](https://api.foojay.io/disco/v3.0/packages)，用 `accepts_candidate` 过滤后交给 `install_disco`。
2. 支持 Temurin、Liberica、Zulu、GraalVM、Semeru、Corretto。每个主版本按 JRE、JDK 和各自的 JavaFX 变体独立保留最新 GA 构建。排除 Liberica Lite、大小无效和平台不符的包。Linux 还检查 libc。
3. Mojang 校验清单和原始文件。Disco 通过包 ID 查询校验和，要求 SHA-256 或 SHA-512。缺失或不支持的校验信息会使安装失败。只在临时目录解压，检查 Java Home、架构、主版本和包类型后才替换旧安装。
4. 托管目录按系统、架构、发行版、包类型和主版本隔离，Mojang 按组件隔离。显式复用时校验整棵目录的 SHA-256 指纹。构建变化、内容损坏或者主动要求刷新时重新下载。修复以整个安装为单位。桌面扫描只读取元数据，避免每次启动都读取全部文件。

## Rust crate 调查

| 候选 | 结论 |
| --- | --- |
| [java-locator 0.1.10](https://crates.io/crates/java-locator) | 侧重定位本机 Java 和 JNI 库。项目需要保留多个可选运行时、管理托管目录，继续使用现有扫描逻辑。 |
| [jpre 0.3.3](https://crates.io/crates/jpre) | 独立 JDK 管理工具，AGPL-3.0-or-later。项目已有传输、取消和安装流程，直接调用 Disco HTTP 接口。 |
| [object 0.40.0](https://crates.io/crates/object/0.40.0) | 复用锁文件已有版本，仅启用读取 PE、ELF 和 Mach-O 所需功能。实测 Mojang Java 21 的 release 文件缺少系统与架构字段，可读取启动程序补足，无需运行它。 |
| [tar 0.4.47](https://crates.io/crates/tar/0.4.47) | 关闭默认 xattr，配合现有 flate2 流式处理 tar.gz。Windows 沿用 zip。下载、摘要、临时目录和版本比较沿用项目实现。 |

## 验证范围

常规测试用临时目录和合成清单覆盖版本、候选、解包、缓存损坏与取消替换。联网测试单独执行，使用临时仓库，不运行下载的 Java。

```sh
cargo test --lib -p launcher-core --locked java:: -- --ignored --nocapture
```

Windows x64 已验证六个发行版的目录，以及 Temurin 21 JRE 和 Mojang Java 21 的下载、校验、安装、离线复用和卸载。其余发行版的实际安装、Linux 和 macOS 真机运行、游戏启动及桌面管理界面仍需分别验证。
