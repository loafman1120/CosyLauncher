# CosyLauncher 与 HMCLCore 功能差距

## 调查范围

本报告对照 CosyLauncher 的 `crates/launcher-core` 与 HMCL 的 `HMCLCore`。参考 HMCL 提交为 `2ab99ebef`。当前目录清点得到 HMCLCore 约 437 个 Java 源文件和 57 个测试类，CosyLauncher 核心有 21 个 Rust 源文件，核心测试数量为 0。

本报告只记录核心功能，不包含 GPUI 页面设计。CosyLauncher 工作区已有未提交修改 `apps/desktop/src/game.rs`，本次调查没有修改该文件。

## 已覆盖的基础能力

- 游戏目录扫描、版本清单解析、基础继承和 patches 合并
- 原版、Fabric、Quilt、Legacy Fabric 和 LiteLoader 的基础安装入口
- Forge、NeoForge 和 OptiFine 安装器的基础处理
- 客户端、资产、库文件和原生库的下载与校验
- 离线账号、Microsoft 设备码登录和基础 Yggdrasil 登录
- Java 本机发现和 Mojang Runtime 安装
- 启动参数生成和 Java 进程启动
- Mod 元数据识别、Mod 文件启用和禁用
- Modrinth、CurseForge、MultiMC、MCBBS 和 Server 整合包的基础识别
- 整合包文件导入、组件需求解析和 Modrinth 导出
- 世界信息、`servers.dat` 和部分 Schematic/NBT 数据读取
- 少量常见启动错误分类

相关实现主要位于 `crates/launcher-core/src/repository.rs`、`manifest.rs`、`install.rs`、`forge.rs`、`launch.rs`、`account.rs`、`java.rs`、`modpack/` 和 `addon.rs`。

## 主要缺口

### 游戏清单和版本兼容

CosyLauncher 的清单合并可以处理标准现代版本，但还没有 HMCL 的完整标准化和历史版本兼容层。缺少的内容包括：

- `LaunchManifestNormalizer` 的旧版 LaunchWrapper、ModLauncher 和 BootstrapLauncher 修复
- 重复 ASM 库、旧库替换和 successor 处理
- 完整的 Java 版本约束
- Cleanroom 支持
- 旧版 Forge、OptiFine 和遗留启动参数兼容
- 多层 patch 的完整元数据合并和冲突处理

HMCL 参考文件包括 `HMCLCore/src/main/java/org/jackhuang/hmcl/game/LaunchManifestNormalizer.java`、`JavaVersionConstraint.java` 和 `GameInstancePatch.java`。

### 启动器和进程管理

当前启动流程主要生成参数并启动进程。HMCL 还提供以下能力：

- 原生库解压和生命周期管理
- JVM 默认参数、内存和 GC 策略
- 代理、Quick Play、服务器和世界参数
- 命令长度限制处理
- Log4j 配置提取和修复
- 环境变量生成、启动脚本和进程优先级
- stdout/stderr 转发、退出等待和运行时事件
- 崩溃报告和游戏 dump

参考 `HMCLCore/src/main/java/org/jackhuang/hmcl/launch/DefaultLauncher.java`、`ExitWaiter.java`、`StreamPump.java` 和 `game/GameDumpGenerator.java`。

### 下载、缓存和任务体系

CosyLauncher 的 `Downloader` 已支持并发、重试、临时文件和校验，但还缺少：

- 独立缓存仓库和库索引
- 依赖任务图和可恢复任务
- 下载暂停、续传和 Range 请求
- 组件完成度检查
- 下载候选和镜像策略
- Forge 专用缓存
- 细粒度下载任务事件和失败分类

参考 `download/DefaultCacheRepository.java`、`DefaultDependencyManager.java`、`DownloadCandidates.java`、`task/FileDownloadTask.java` 和 `game/GameVerificationFixTask.java`。

### Mod、资源包和数据包

当前 `addon.rs` 主要覆盖 Mod 识别和文件启停。缺少：

- LiteMod 和完整 `pack.mcmeta` 识别
- DataPack 管理
- ResourcePack 管理、版本兼容和排序
- Mod 依赖、冲突和更新检查
- Modrinth 与 CurseForge 的完整项目、版本和依赖查询
- 本地文件与远程项目关联

参考 `addon/LocalAddonManager.java`、`addon/mod/ModManager.java`、`addon/resourcepack/ResourcePackManager.java`、`addon/datapack/DataPack.java` 和 `addon/update/AddonUpdates.java`。

### 加载器和安装器

`install::Loader` 当前只有 Fabric、Quilt 和 Legacy Fabric。Forge 与 NeoForge 需要另行传入安装器。以下能力仍不完整：

- Fabric、Quilt 和 Legacy Fabric API 安装
- NeoForge 官方版本列表和安装任务
- Cleanroom 安装
- LiteLoader 远程版本查询
- Forge 新旧版本安装任务的完整差异
- 安装中断恢复、重复安装修复和结果验证

参考 `download/fabric/`、`quilt/`、`legacyfabric/`、`neoforge/`、`cleanroom/`、`forge/`、`liteloader/` 和 `optifine/`。

### 整合包

当前实现可以读取多种 manifest，并将文件导入新目录。下列 HMCL 能力还没有完整覆盖：

- MultiMC 自定义 patch 和实例配置合并
- CurseForge 远程安装、可选文件和项目缓存
- MCBBS 整合包完整安装与导出
- Server Modpack 远程同步、本地安装与导出
- 整合包更新任务、备份和失败回滚
- 依赖变更分析和多加载器组合

参考 `modpack/ModpackInstallTask.java`、`ModpackUpdateTask.java`、`modrinth/`、`curse/`、`mcbbs/`、`multimc/` 和 `server/`。

### 账号、皮肤和 Authlib Injector

现有账号流程覆盖常见登录路径，但缺少：

- 角色选择和细粒度账号异常
- Microsoft 皮肤、披风和皮肤上传
- 完整 Yggdrasil Profile、Texture 和 Property 处理
- Authlib Injector 的自动发现、下载、解压和版本管理
- 多账号统一持久化管理

参考 `auth/microsoft/MicrosoftService.java`、`auth/authlibinjector/`、`auth/yggdrasil/` 和 `auth/offline/`。

### Java 管理

当前实现支持系统路径扫描和 Mojang Runtime 安装。缺少：

- Disco Java API 和多发行版支持
- 更完整的架构、平台和包类型匹配
- Java 版本约束推导
- Java 下载候选比较、缓存和修复

参考 `java/JavaRepository.java`、`download/java/disco/`、`download/java/mojang/` 和 `game/JavaVersionConstraint.java`。

### 世界、服务器和 Schematic

当前实现以读取为主。HMCL 还支持：

- 世界锁定、重命名、删除、复制和导出
- 世界图标、版本和兼容性检查
- Quick Play 世界支持
- `servers.dat` 条目图标、隐藏状态、资源包状态、编辑和删除
- Schematic 类型区分、Litematic/Schem 专用信息和预览图

参考 `game/World.java`、`server/Server.java`、`server/ServersDatFile.java`、`schematic/Schematic.java`、`LitematicFile.java` 和 `SchemFile.java`。

### 平台和通用基础设施

HMCLCore 的平台与工具层还包括 CPU、GPU、内存、操作系统、Windows 注册表、Shell Link、macOS/Linux 硬件探测、TLS 安全、ZIP/TAR 文件树、版本范围、JSON Schema、事件系统和任务执行器。CosyLauncher 目前没有对应的完整模块。

## 测试差距

CosyLauncher 核心目前没有测试。应优先补充：

- 清单继承、patch 优先级、平台规则和损坏 JSON
- 重复库、旧库替换和 Java 版本匹配
- 下载校验、重试、取消和安装中断
- Forge、NeoForge、OptiFine 和整合包导入
- Microsoft/Yggdrasil 登录失败场景
- Mod 元数据、路径穿越和整合包大小限制
- 启动参数占位符和启动失败分类
- 世界、`servers.dat` 和 NBT 数据读写

## 建议实现顺序

### P0

1. 建立 `launcher-core` 单元测试和集成测试
2. 完善清单标准化、Java 版本约束和旧版本启动兼容
3. 完善原生库、进程生命周期和启动失败处理
4. 建立下载缓存、依赖任务和修复体系
5. 完成 Forge、NeoForge、OptiFine 的常见版本安装验证

### P1

1. 完整 Mod、ResourcePack 和 DataPack 管理
2. 完善 Modrinth、CurseForge 项目和版本查询
3. 实现 MultiMC patch、CurseForge、MCBBS 和 Server 整合包流程
4. 增加整合包备份、更新和回滚
5. 补齐 Authlib Injector、皮肤和角色管理

### P2

1. 增加 Disco Java 和完整 Java 发行版管理
2. 增加世界管理、Schematic 类型和预览
3. 建立 Windows、macOS、Linux 的平台硬件能力
4. 补齐 HMCLCore 通用网络、压缩、版本和工具模块

## 当前判断

CosyLauncher 已完成基础启动器核心骨架，能够覆盖一部分现代 Minecraft 版本的扫描、下载、安装和启动。它还没有达到 HMCLCore 的兼容性、生态管理、任务体系和平台能力覆盖。当前最优先的三条链路是清单标准化与启动兼容、下载缓存与依赖任务、整合包与 Mod 生态管理。
