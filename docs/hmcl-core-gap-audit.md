# HMCLCore 与 CosyLauncher Core 功能审计

审计对象是当前工作区的 `crates/launcher-core` 与同级目录 `../HMCL/HMCLCore`。判断标准是是否存在可调用的核心能力，而不是是否已经接入桌面 UI。CosyLauncher 的基础实现按“已覆盖”“部分覆盖”“未覆盖”区分。HMCL 的通用 Java 工具类不会自动变成 CosyLauncher 的产品需求，但其中影响启动、安装、数据兼容和安全的能力列入缺口。

## 结论

CosyLauncher 已覆盖现代版本的主干流程。现有能力包括版本清单扫描与继承、原版文件修复、Fabric/Quilt/Legacy Fabric、部分 Forge/NeoForge/OptiFine/LiteLoader 安装、Microsoft 设备码登录、离线账号、基础 Yggdrasil 登录、Java 发现与托管安装、Modrinth 与多种整合包格式导入、Modrinth 导出、社区目录查询、启动计划和基础崩溃原因识别。

与 HMCLCore 相比，尚未完成的核心能力集中在以下方面。

1. 启动清单标准化和历史加载器兼容仍不完整。
2. 下载缺少可恢复任务、Range/ETag 续传、依赖任务图和共享缓存仓库。
3. Mod、资源包、数据包缺少完整的本地管理、依赖冲突、更新和回滚生命周期。
4. 整合包只有导入骨架，缺少远程供应商、更新、备份回滚和 MultiMC 自定义补丁。
5. Authlib Injector、完整角色和皮肤纹理能力未完成。
6. 通用任务与事件模型、日志诊断导出、世界和投影的完整管理未完成。
7. HMCL 的跨平台工具和历史兼容测试明显更完整。

## 分域对照

### `addon` 模组与资源管理

**已覆盖**

- `addon.rs` 可以读取部分 Fabric、Quilt、Forge 和 LiteLoader Mod 元数据，并通过改名启用或禁用文件。
- `addon/community.rs` 已有 Modrinth 与 CurseForge 搜索、版本和文件查询，也能区分 Mod、整合包、数据包、资源包和 Shader 分类。

**部分覆盖或缺失**

- 没有 HMCL `LocalAddonManager`、`ModManager` 的统一本地条目和扫描生命周期。
- 没有完整的 Fabric、Forge 新旧格式、LiteMod、Quilt、`pack.mcmeta` 元数据模型。
- 没有本地 Mod 依赖图、冲突诊断、批量启停、更新检查、批量更新和回滚。
- 没有 `ResourcePackManager` 和 `DataPack` 的本地管理。当前社区分类不等于本地资源包和数据包生命周期。
- 远程项目、已安装文件、更新版本之间没有关联模型。

参考 HMCL `addon/LocalAddonManager.java`、`addon/mod/ModManager.java`、`addon/resourcepack/ResourcePackManager.java`、`addon/datapack/DataPack.java`、`addon/update/AddonUpdates.java`。

### `auth` 账号、角色与皮肤

**已覆盖**

- `account.rs` 有离线 UUID、Microsoft 设备码登录、刷新、过期判断和系统凭据保存。
- `account/saved.rs` 有多账号索引、切换、删除和失败恢复。
- `account/yggdrasil.rs` 有登录、令牌校验、角色列表、角色选择、刷新和 authlib-agent 参数生成。

**部分覆盖或缺失**

- 没有 HMCL 的统一账号工厂和完整账号异常分类。
- Yggdrasil 只保留角色 ID 和名称，缺少完整 Profile、Property、Texture 和模型信息。
- 没有 Authlib Injector 服务元数据发现、下载、解压、缓存和版本复用。当前 Yggdrasil 入口要求调用方传入可信本地 JAR。
- 没有第三方角色的皮肤、披风、纹理读取和上传管理。
- 离线账号只有基础身份和皮肤 URL 字段，没有 HMCL 离线皮肤资源标准化能力。

参考 HMCL `auth/authlibinjector/`、`auth/yggdrasil/`、`auth/offline/`、`auth/AccountFactory.java`。

### `download` 下载、缓存与任务

**已覆盖**

- `download.rs` 有并发限制、重试、取消、有界进度、统计、本地文件校验、临时文件发布、大小校验、SHA-1/SHA-512 校验和多 URL 顺序尝试。

**部分覆盖或缺失**

- 没有 HMCL `DefaultCacheRepository` 的共享缓存索引和缓存清理策略。
- 没有 `DownloadCandidate`、镜像优先级、HTTP 状态分类和候选切换策略的完整抽象。
- 没有 Range/ETag 断点续传，进程退出后未完成文件不能作为可恢复任务继续使用。
- 没有依赖任务图、持久化任务、子任务进度聚合和统一下载异常层。
- 游戏、组件、补丁和 Java 下载没有统一的完成度检查与修复任务模型。

参考 HMCL `download/DefaultCacheRepository.java`、`DefaultDependencyManager.java`、`DownloadCandidate.java`、`DownloadCandidates.java`、`task/FetchTask.java`、`task/FileDownloadTask.java`。

### `event` 与 `task`

CosyLauncher 使用 Tokio、取消令牌、下载通道和 `spawn_blocking`，这能支撑当前少量流程，但不等价于 HMCL 的任务层。缺少 `Task`、`TaskExecutor`、调度器、子任务依赖、任务事件、监听器、缓存任务、失败传播和统一取消协议。也没有 `event/EventManager` 的订阅生命周期、优先级和跨模块事件总线。

参考 HMCL `task/` 和 `event/`。

### `game` 版本、实例与启动清单

**已覆盖**

- `manifest.rs`、`repository.rs` 有 JSON 解析、父版本继承、patch 层、平台规则、库筛选、资产索引和版本扫描。
- `launch.rs` 有 classpath、JVM/游戏参数展开、环境变量、启动目录隔离和原生库临时目录保持。
- `diagnostics.rs` 有一组基础日志信号识别。

**部分覆盖或缺失**

- 没有 HMCL `LaunchManifestNormalizer` 的完整 LaunchWrapper、ModLauncher、BootstrapLauncher 和历史补丁兼容层。
- 实例只有扫描和解析，没有草稿、提交、重命名、回滚、删除、冲突恢复和安全多文件替换。
- 没有 `GameComponentAnalyzer`、游戏 dump 生成和完整的启动前组件诊断。
- Quick Play、代理、渲染器、进程优先级、命令长度限制和启动脚本模型缺失。
- JVM 内存默认策略、Log4j 配置提取和修复、退出等待、流泵、进程状态回调缺失。
- 世界管理目前只有 `data.rs` 的单次读取。没有锁检测、删除、备份、排序和完整元数据编辑。
- 仅有基础 `servers.dat` 读写，没有服务器图标、资源包状态、隐藏状态、修改/删除/排序/去重和地址标准化。

参考 HMCL `game/DefaultGameRepository.java`、`DefaultGameRepositoryDraft.java`、`DefaultGameInstance.java`、`LaunchManifestNormalizer.java`、`GameComponentAnalyzer.java`、`GameDumpGenerator.java`、`launch/DefaultLauncher.java`、`launch/ExitWaiter.java`、`launch/StreamPump.java`。

### `download` 下的加载器和安装器

CosyLauncher 已有 `install.rs`、`forge.rs`、`optifine.rs` 和 `modpack/components.rs`，但覆盖范围低于 HMCL 的独立安装任务。

- Fabric、Quilt、Legacy Fabric 目前主要是 profile 清单安装，缺少 HMCL 的 Fabric API、Quilt API 和 Legacy Fabric API 安装任务模型。
- Forge 和 NeoForge 已能处理部分新旧 profile 与 processor，但缺少完整版本枚举、各历史格式和跨文件事务回滚。
- OptiFine 有基础清单生成，缺少完整版本查询、安装器兼容矩阵和重复安装恢复。
- LiteLoader 只有调用方提供 URL 和库列表的安装入口，没有远程版本查询和完整兼容策略。
- Cleanroom 完全缺失。
- 安装失败后没有跨文件备份、恢复和可重试事务。当前 `install_manifest` 主要保证最终清单文件的原子发布。

参考 HMCL `download/fabric/`、`download/quilt/`、`download/legacyfabric/`、`download/forge/`、`download/neoforge/`、`download/optifine/`、`download/liteloader/`、`download/cleanroom/`。

### `modpack` 整合包

**已覆盖**

- `modpack/import.rs` 能识别 CurseForge、MultiMC、MCBBS 和 Server manifest，并导入基础文件。
- `modpack.rs` 能导入 Modrinth `.mrpack`，校验文件哈希和环境标记。
- `modpack/components.rs` 能解析基础游戏和单一加载器需求，并安装部分组件。
- `modpack/export.rs` 能导出选定文件的 Modrinth 包。

**部分覆盖或缺失**

- MultiMC 的自定义 patch、实例配置和多层继承没有安装实现。
- CurseForge、MCBBS、Server 只有本地 manifest 骨架，没有 HMCL 的远程 provider、下载、服务端/客户端分离和完成任务。
- 没有整合包更新、版本差异、依赖变更分析、备份、失败回滚和恢复。
- 组件模型只允许一个加载器，不能表达 HMCL 中更复杂的多组件组合。
- 导出只覆盖 Modrinth，缺少 CurseForge、MCBBS 和服务端导出流程。

参考 HMCL `modpack/ModpackInstallTask.java`、`ModpackUpdateTask.java`、`modpack/modrinth/`、`modpack/curse/`、`modpack/mcbbs/`、`modpack/multimc/`、`modpack/server/`。

### `java`

CosyLauncher 的 `java.rs` 已覆盖本机发现、注册、版本约束、Mojang/Foojay 运行时下载、校验和卸载基础能力，这是已完成度较高的域。仍有以下差距。

- 发行版安装和修复尚未形成 HMCL 的统一远程版本和任务接口。
- 多发行版、历史快照、Linux/macOS 真机、架构差异和离线复用缺少完整验证。
- 桌面端尚未提供完整 Java 管理入口，核心能力不能直接等同于用户可用功能。

参考 HMCL `java/JavaRepository.java`、`download/java/disco/`、`download/java/mojang/`。

### `image`

CosyLauncher 的 `image.rs` 已支持受大小限制的本地、字节和 HTTP(S) 图片读取、常见格式解码、缩放和玩家头像裁剪。仍缺少 HMCL 图片缓存、对象生命周期、远程 URL 类型适配、动画帧策略，以及与皮肤、世界、资源包和 Mod 元数据的统一关联。

### `schematic`

`data.rs` 目前只读取压缩 NBT 并返回尺寸、作者、名称和原始树。没有 HMCL `SchematicType`、Litematic、Schem、原版 Structure 的专用解析模型，也没有区域、版本、方块数量、时间信息和预览接口。

参考 HMCL `schematic/Schematic.java`、`LitematicFile.java`、`SchemFile.java`、`NBTStructureFile.java`。

### `platform` 与 `util`

CosyLauncher 已有操作系统、CPU、显卡、内存、页面文件和三平台基础显卡探测。HMCL 仍额外提供大量平台与通用基础设施，当前没有对应实现或只在局部使用。

- Windows 注册表、Shell Link、窗口和系统 API 不完整。
- macOS 设备型号、Homebrew、Objective-C 系统信息不完整。
- Linux 专用 CPU/GPU 探测和 ARM SoC 识别不完整。
- 缺少统一原生进程、命令构建、操作系统能力抽象。
- `archive.rs` 只提供内部 ZIP 解压和路径校验，没有 HMCL 的公开 ZIP/TAR 文件树抽象，通用 TAR 支持也不完整。
- 缺少版本范围、Jar 版本探测、ServerAddress、HostAndPort、HTTP/TLS 工具、JSON Schema、原始 JSON 保留、皮肤标准化、日志事件和其他 HMCL util 能力。

这些工具只有在对应产品功能需要时才应逐项补齐，不建议为了类名对齐而全部复制。

## 测试差距

当前 CosyLauncher 核心有 44 个测试，主要覆盖账号保存与授权边界、下载缓存取消、图片解码、Java 约束和部分平台逻辑。HMCLCore 有 57 个测试类，并带有大量崩溃日志、启动日志、压缩包、皮肤和平台资源。

CosyLauncher 仍缺少以下关键测试族。

- 多层清单继承、patch 优先级、LaunchWrapper/ModLauncher/BootstrapLauncher 历史清单。
- 资产、原生库、库 successor 替换和缺失依赖修复。
- Range/ETag 续传、断流、HTTP 206/416、跨重启缓存恢复。
- Forge、NeoForge、OptiFine 和各整合包格式的真实样本。
- Mod 元数据、依赖冲突、资源包、数据包、世界、服务器和投影文件。
- 账号失败分类、Authlib Injector、平台失败和日志脱敏导出。

`cargo test --workspace --all-features --locked` 在本次审计中通过，核心 39 个测试通过、5 个外部环境测试忽略。通过只说明现有测试保持绿色，不能证明上述兼容功能已经具备。

## 建议优先级

### P0 可靠启动与安装

1. 建立清单标准化和历史加载器兼容层。
2. 补齐启动参数、JVM 内存、命令长度、Log4j 和进程监控策略。
3. 建立可恢复下载、共享缓存、依赖任务和安装事务模型。
4. 用 Forge、NeoForge、OptiFine 真实版本样本验证安装与启动。

### P1 生态完整性

1. 完成 Mod、资源包、数据包的本地管理和依赖冲突分析。
2. 完成整合包更新、备份、失败回滚和 MultiMC 自定义 patch。
3. 补齐 Authlib Injector、角色、纹理和皮肤能力。

### P2 平台与工具

1. 接入桌面 Java 管理并做三平台验证。
2. 完成世界、服务器、Schematic 的完整模型和编辑接口。
3. 建立统一任务与事件协议，再补充平台 util 和诊断导出。

## 边界说明

本审计没有把 HMCLCore 的每个 Java 工具类都当成必须复制的需求。已经由 Rust 以不同结构覆盖的能力按“部分覆盖”处理。没有实际网络授权、游戏下载、加载器安装和三平台运行验证的能力，只能视为接口或基础实现，不能视为达到 HMCL 的兼容级别。
