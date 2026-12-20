# CosyLauncher Core 与 HMCLCore 功能差距

## 重新审计范围

本报告重新对照 CosyLauncher `crates/launcher-core` 与 HMCL `HMCLCore` 的全部 Java 功能包、测试和主要资源。

- CosyLauncher 审计基线为提交 `893cf75`
- HMCL 审计基线为提交 `2ab99ebef`
- HMCLCore 有 437 个 Java 源文件、33 个主要资源文件和 57 个测试类
- CosyLauncher 核心有 28 个 Rust 源文件和 23 个测试函数，其中当前工作区测试有 21 个通过、2 个因外部授权或系统凭据而忽略

“已实现”表示核心有可以调用的实现。“部分实现”表示只有解析、基础路径或单一服务流程，不能等同于 HMCL 的完整能力。“未实现”表示目前没有对应核心模块。

## 总体结论

CosyLauncher 已经完成现代 Minecraft 版本的基础骨架，包括版本扫描、清单合并、文件修复、原版和部分加载器安装、账号登录与保存/恢复、Java 发现、启动计划、整合包导入、社区目录查询、图片加载和部分平台硬件探测。

与整个 HMCLCore 相比，仍然缺少四类关键能力：

1. 游戏清单标准化和历史版本兼容
2. 下载缓存、Range/ETag 续传、依赖任务和可恢复任务体系
3. Mod、资源包、数据包和整合包的完整生命周期
4. 账号扩展、平台工具、通用基础设施和完整测试体系

本轮以当前提交重新核对。账号保存/恢复、图片加载、社区目录分类、下载统计、启动隔离、部分库 successor 替换以及核心测试都按现状计入已实现或部分实现，不再把它们列为完全缺失。

## 按 HMCLCore 包的对照

### `addon`，部分实现

CosyLauncher 已有 Fabric、Quilt、Forge、NeoForge 和部分 LiteLoader 元数据识别，Mod 文件启用和禁用，以及 Modrinth、CurseForge 社区项目和文件搜索。社区层也已区分 Mod、整合包、数据包、资源包和 Shader。

仍缺少本地 Mod 管理器和统一本地条目模型，完整 Fabric、Forge 新旧版、LiteMod、Quilt、`pack.mcmeta` 元数据模型，Mod 依赖和冲突分析，更新检查、批量更新和回滚，ResourcePack 与 DataPack 生命周期，远程项目和本地文件关联，以及项目详情、变更记录和依赖解析。

参考 HMCL `addon/LocalAddonManager.java`、`addon/mod/ModManager.java`、`addon/resourcepack/ResourcePackManager.java`、`addon/datapack/DataPack.java`、`addon/update/AddonUpdates.java`。

### `auth`，部分实现

CosyLauncher 已有离线账号、Microsoft 设备码登录、凭据库刷新、账号索引保存/恢复/离线切换/删除、Yggdrasil 登录、角色列表和 authlib-agent 参数注入。

仍缺少统一账号工厂和角色选择抽象，细粒度账号异常，Microsoft 皮肤、披风、纹理读取和上传，完整 Yggdrasil Profile/Texture/Property 处理，Authlib Injector 服务发现、下载、解压和缓存，以及多账号列表管理和离线皮肤标准化。

参考 HMCL `auth/microsoft/`、`auth/authlibinjector/`、`auth/yggdrasil/` 和 `auth/offline/`。

### `download`，部分实现

CosyLauncher 已有并发下载、重试、取消、有界进度、下载统计、本地缓存校验、临时文件、大小和 SHA-1/SHA-512 校验，以及多 URL 顺序尝试。

仍缺少 HMCL 的缓存仓库和库索引，下载候选与镜像优先级，依赖任务图，任务状态和持久化任务，HTTP Range/ETag 续传，游戏/组件/补丁完成度检查，Forge 专用缓存和统一下载异常体系。

HMCL 的 `FetchTask` 已实现 Range、ETag 和部分内容恢复。参考 `download/DefaultCacheRepository.java`、`DefaultDependencyManager.java`、`DownloadCandidate.java`、`DownloadCandidates.java`、`task/FileDownloadTask.java`、`task/FetchTask.java`。

### `event`，未实现

HMCL 有事件对象、事件管理器和事件优先级。CosyLauncher 目前只有下载进度通道和少量 watch 状态，没有统一事件总线、订阅生命周期、优先级或跨任务事件模型。

参考 HMCL `event/Event.java`、`EventManager.java`、`EventPriority.java`。

### `game`，部分实现

CosyLauncher 已有版本仓库扫描、清单解析、继承和 patch 合并、库依赖筛选、资产索引、启动参数、基础隔离策略和崩溃原因初步分析。文件层已经包含若干库 successor 替换规则，不能再把库替换整体列为完全缺失。

仍缺少 `LaunchManifestNormalizer` 的完整 LaunchWrapper、ModLauncher 和 BootstrapLauncher 修复，实例草稿/提交/回滚/重命名，版本组件分析，Quick Play、代理、渲染器和进程优先级模型，世界完整管理，游戏 dump，Cleanroom 和更多遗留版本兼容逻辑。

参考 HMCL `game/DefaultGameRepository.java`、`DefaultGameRepositoryDraft.java`、`DefaultGameInstance.java`、`LaunchManifestNormalizer.java`、`JavaVersionConstraint.java`、`GameComponentAnalyzer.java`、`GameDumpGenerator.java`。

### `image`，部分实现

CosyLauncher 已有有大小限制的本地、字节和 HTTP(S) 图片读取，以及 PNG/JPEG/GIF/WebP/BMP 解码和缩放。

仍缺少 HMCL 的图片缓存、图片对象生命周期、远程 URL 类型适配、动画帧策略和与皮肤、世界、资源包、Mod 元数据的统一关联。

参考 HMCL `image/ImageLoader.java`。

### `java`，部分实现

已接入 Java 约束推导和桌面自动选择。核心支持系统发现、外部路径登记、托管安装、校验、修复、升级和卸载，提供 Mojang 和 Foojay Disco 六个发行版的接口。详见 [Java 调查与验证](java-investigation.md)。

仍需补充历史快照识别、Linux 和 macOS 真机验证、更多发行版安装验证与桌面管理入口。

参考 HMCL `java/JavaRepository.java`、`download/java/disco/`、`download/java/mojang/`、`game/JavaVersionConstraint.java`。

### `launch`，部分实现

CosyLauncher 已有启动目录隔离、classpath、JVM 和游戏参数展开、环境变量、原生库临时目录保持、Java 进程启动和 stdout/stderr 继承。

仍缺少 HMCL 默认 JVM 参数和内存策略，命令长度限制，进程优先级、启动脚本、监控器和退出等待器，流泵和进程状态回调，Log4j 配置提取与修复，Quick Play/代理/服务器/世界/渲染器模型，完整启动异常，崩溃报告和游戏 dump。

参考 HMCL `launch/DefaultLauncher.java`、`ExitWaiter.java`、`StreamPump.java`、`game/LaunchOptions.java`、`game/GameDumpGenerator.java`。

### `modpack`，部分实现

CosyLauncher 已有 Modrinth `.mrpack` 导入、CurseForge/MultiMC/MCBBS/Server manifest 识别、文件导入、组件需求解析和 Modrinth 导出。CurseForge 导入已处理项目文件号、可选文件和 API Key 要求。

仍缺少 MultiMC 自定义 patch 和实例配置，CurseForge 远程安装和完整导出，MCBBS 与 Server Modpack 供应商流程，整合包更新和依赖变更分析，备份、失败回滚、多加载器组合、统一元数据模型，以及服务端与客户端文件分离。

参考 HMCL `modpack/ModpackInstallTask.java`、`ModpackUpdateTask.java`、`modrinth/`、`curse/`、`mcbbs/`、`multimc/`、`server/`。

### `schematic`，部分实现

CosyLauncher 可以读取若干 NBT 压缩结构并提取尺寸、作者、名称和原始树。

仍缺少 SchematicType 类型识别，Litematic、Schem 和原版 NBT Structure 专用模型，区域/版本/方块数量/时间信息，以及统一预览图像接口。

参考 HMCL `schematic/Schematic.java`、`LitematicFile.java`、`SchemFile.java`、`NBTStructureFile.java`。

### `server`，部分实现

CosyLauncher 可以读取、列出、新增和保存 `servers.dat`。

仍缺少服务器图标、隐藏状态、资源包状态，条目修改/删除/排序/去重，文件哈希和完整安全保存，地址和端口标准化，以及与 Quick Play 和实例目录的关联。

参考 HMCL `server/Server.java` 和 `ServersDatFile.java`。

### `task`，未实现

CosyLauncher 使用 Tokio、取消令牌、下载通道和 `spawn_blocking`，但没有 HMCL 的通用任务层。缺少 Task、TaskExecutor、调度器、子任务依赖、任务事件、任务监听器、缓存任务、进度聚合、失败传播和 UI/核心统一任务协议。

参考 HMCL `task/Task.java`、`TaskExecutor.java`、`Schedulers.java`、`TaskEvent.java`、`FileDownloadTask.java`。

### `util`，大部分未实现

CosyLauncher 已有少量路径、版本比较、压缩、NBT、下载和错误工具。仍缺少 HMCL 的版本范围和 Jar 版本检测，PortablePath、HostAndPort、ServerAddress，ZIP/TAR 文件树，HTTP/TLS/HTTP Server，JSON Schema 和原始 JSON 保留，Base64/MurmurHash/Zlib，事件回调，不可变集合，日志事件，ASM、NBT、皮肤标准化和图像辅助工具。

CosyLauncher 的 `archive.rs` 是核心内部模块，主要提供 ZIP 相对路径校验、解压和原生库处理。它没有 HMCL `ArchiveFileTree`、`TarFileTree`、`ZipFileTree` 的公开文件树抽象，也没有 TAR 支持。

参考 HMCL `util/` 下的 158 个 Java 文件，重点包括 `util/io/`、`util/versioning/`、`util/gson/`、`util/platform/`、`util/tree/` 和 `util/skin/`。

## 安装器对照

CosyLauncher 直接公开的 `install::Loader` 仍只有 Fabric、Quilt 和 Legacy Fabric。Forge、NeoForge、OptiFine 和 LiteLoader 走独立入口。Forge 处理器已经覆盖部分新旧 profile，NeoForge 已有两个发行分支，OptiFine 已能生成 LaunchWrapper 清单。

仍缺少 Fabric API、Quilt API、Legacy Fabric API、NeoForge 官方远程版本模型、Cleanroom、LiteLoader 远程版本查询、完整 Forge 新旧版本差异、安装中断恢复、重复安装修复和跨文件回滚。

参考 HMCL `download/fabric/`、`quilt/`、`legacyfabric/`、`neoforge/`、`cleanroom/`、`forge/`、`liteloader/`、`optifine/`。

## 平台能力对照

CosyLauncher 已新增操作系统版本、CPU、显卡、内存、页面文件和 Linux/macOS/Windows 显卡探测。相比 HMCL 仍缺少 Windows 注册表完整访问、Shell Link、窗口和系统 API，macOS 设备型号/Homebrew/Objective-C 信息，Linux CPU/GPU 专用探测和 ARM SoC 识别，以及完整原生进程、命令构建和操作系统能力抽象。

参考 HMCL `util/platform/`、`util/platform/windows/`、`util/platform/macos/`、`util/platform/linux/`。

## 测试和资源差距

CosyLauncher 核心当前有 23 个测试函数，主要覆盖账号保存/恢复、账号授权、下载缓存和取消、图片解码、平台供应商和 Windows 版本解析。HMCLCore 有 57 个测试类，另外还有约 92 个日志/崩溃报告等测试资源。

CosyLauncher 仍缺少多层继承、patch 优先级、历史清单修复、资产/原生库、缓存/续传、加载器安装、账号失败、Mod 依赖、整合包回滚、世界/服务器/Schematic、平台失败和崩溃日志脱敏测试。

HMCLCore 还有语言表、默认脚本、皮肤图片、平台数据库和测试证书等资源。CosyLauncher 没有对应的资源加载、国际化、皮肤资源和平台数据库模块。是否引入这些资源需要结合产品范围决定。

## 当前桌面接入边界

桌面端目前已经接入版本扫描、账号登录和恢复、原版目录浏览与安装、社区项目搜索/文件下载、基础启动会话、图片艺术图加载和国际化。核心中仍未接入桌面的功能包括 Mod 本地管理、资源包和数据包管理、整合包完整更新、世界管理、服务器编辑、Java Runtime 下载入口、Schematic 详情、崩溃报告导出以及统一任务事件流。因此这些能力即使核心后续补齐，也还需要桌面状态和交互接入。

## 实现优先级

### P0，启动可靠性

1. 建立清单标准化和历史版本兼容层
2. 补齐完整启动参数策略
3. 建立任务、缓存、依赖和修复模型
4. 补齐 Forge、NeoForge、OptiFine 常见版本验证
5. 为清单、下载、启动和安装补充失败场景测试

### P1，生态完整性

1. 完成 Mod、ResourcePack、DataPack 本地管理
2. 增加 Mod 依赖、冲突、更新和回滚
3. 完成 MultiMC、CurseForge、MCBBS 和 Server 整合包流程
4. 增加整合包更新、备份和失败恢复
5. 补齐 Authlib Injector、角色和皮肤能力

### P2，平台和工具

1. 验证 Java 多发行版跨平台安装并接入桌面管理
2. 完成世界管理、Schematic 专用解析和图像加载
3. 完成事件总线、任务框架和通用网络工具
4. 补齐 Windows、macOS、Linux 平台 API
5. 根据产品范围决定国际化、皮肤资源和平台数据库

## 边界和判断说明

本报告按 HMCLCore 的全部 Java 包做功能盘点，不要求 CosyLauncher 逐类复制 Java 设计。Rust 中已经以不同模块覆盖的能力按“已实现”或“部分实现”归类。没有实际网络授权、游戏下载、加载器安装和三平台运行验证的功能，仍按“基础实现”处理，不能视为与 HMCL 达到兼容级别。
