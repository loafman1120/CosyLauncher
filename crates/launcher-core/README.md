# CosyLauncher 核心库

桌面应用持有 Tokio 运行时。文件扫描、NBT 解析、压缩和本地 Mod 检查是同步操作，适合交给 `spawn_blocking`。下列接口不依赖 GPUI。

## 平台信息

`platform::operating_system()` 缓存系统名称、完整版本和清单匹配版本。Windows 11 的规则版本为 `10.0`，Linux 使用内核版本，macOS 使用系统版本。

`platform::cpu()`、`platform::graphics_cards()` 和 `platform::memory()` 可独立调用。硬件探测是同步操作，建议在 `spawn_blocking` 中执行。容量单位为字节，未知值用 `None` 表示。显卡按适配器枚举，显存不计共享内存。Linux 通过 DRM 枚举，按需使用本地 PCI 数据库和 NVIDIA 驱动的 NVML。Windows 的活动页面文件容量与注册表配置分开返回，Linux 和 macOS 返回交换空间信息。

`image::ImageLoader` 使用共享的 `reqwest::Client` 加载 PNG、JPEG、GIF、WebP 和 BMP 图片。`load_file` 与 `load_bytes` 是同步解码，`load_url` 异步请求 HTTP(S)。编码数据默认限制为 16 MiB，可通过 `with_max_bytes` 调整。`ResizeOptions` 可指定宽高、保持比例和滤镜质量。GIF 等动画只解码为单帧，解码与缩放应放到阻塞线程执行。

## 从账号到启动

1. 离线账号使用 `Account::offline`，按 Java 的 `OfflinePlayer:<name>` 约定生成 UUID。Microsoft 登录使用已注册的公共客户端 ID 创建 `Microsoft`，调用 `begin` 获取验证地址和用户码，再调用 `finish` 轮询授权。选择记住账号后，系统凭据库按客户端 ID 和角色 UUID 存储刷新令牌。`refresh` 恢复会话，`forget` 删除本机凭据。
2. 第三方服务使用 `account::yggdrasil::Server`。登录后可列出角色，调用 `refresh` 选择角色，再向 `account` 传入受信任的 authlib-injector JAR。第三方服务密码和 Microsoft 凭据分开使用。禁止记录登录响应、启动参数和令牌。
3. 复用 `Downloader::new` 创建的客户端。构造 `Installer` 时传入游戏根目录、客户端和取消令牌。进度通过可选的有界通道投递，通道拥塞时可能丢弃事件。以异步调用返回值判定成功或失败。
4. `catalog` 返回 Mojang 版本目录。`vanilla` 安装原版。`loader` 添加 Fabric、Legacy Fabric 或 Quilt。其他安装入口有 `forge`、`optifine`、`liteloader`。Forge 和 OptiFine 会运行 Java 代码，只使用来源可信的安装器。安装前先确认目标实例 ID 未被占用。
5. `Repository::scan` 读取游戏根目录。检查 `diagnostics` 后用 `resolve` 获取合并视图。`Java::discover` 查找已有运行时，`Installer::runtime` 可将 Mojang 运行时安装到新目录。调用方按游戏及加载器要求选择 Java。
6. 用 `Platform::current()` 自动获取清单规则所需的系统版本，或用 `Platform::host(version)` 显式指定版本，按需要设置特性以及分辨率、快速启动等占位符。`launch::Isolation::{Shared, All, Modded}` 可选择共享运行目录、所有版本独立目录或仅 Modded 版本独立目录。使用 `Isolation::directory` 解析实例运行目录，再将它传给 `Installer::prepare`。共享的 libraries 和 assets 始终位于游戏根目录。
7. `LaunchOptions` 可额外传入 JVM 参数、游戏参数和进程环境变量，适合内存、窗口标题、Quick Play 及自定义启动器集成。`LaunchPlan::spawn` 将 stdout/stderr 继承到启动器进程，stdin 关闭。保留 `Running` 直到 `child.wait()` 返回，避免过早释放原生库目录。

## 整合包与数据

使用 `Installer::modrinth` 或 `Installer::import_pack` 将客户端文件导入新运行目录。返回值的 `requirements` 解析基础游戏和加载器，再用 `Installer::components` 安装。Forge 系列自动安装需要 Java 路径和受信任的安装器 SHA-1。CurseForge 文件解析需要项目自己的 API 密钥。文件导入与组件安装分别提交，后者失败时前者仍会保留。

`modpack::export::Export` 将选定文件写入 Modrinth 整合包。导出前检查配置文件中是否含有个人信息。`addon` 提供 Mod 识别、启停和远程目录查询。`data` 提供世界、服务器列表和投影元数据接口。`diagnostics::analyze` 识别常见启动异常。

## 参考实现与差异

| HMCLCore 参考 | 本库处理 |
| --- | --- |
| MicrosoftService、OfflineAccountFactory、YggdrasilService | Xbox 与 Minecraft 令牌分步交换，角色接口返回 404 时区分缺少许可和缺少角色 |
| FileDownloadTask、GameAssetDownloadTask | 按顺序尝试候选地址，临时文件校验后发布。校验以清单提供的大小和摘要为准，缺少摘要时无法保证内容一致 |
| DefaultGameRepositorySnapshot、LaunchManifestNormalizer、DefaultLauncher | 先父后子合并参数，按平台筛选依赖，按参数列表创建进程。多份有效清单和 ID 冲突交给调用方处理 |
| DefaultGameBuilder、DefaultGameInstance、DefaultLauncher | 默认运行目录是共享游戏根目录，`enableIsolation()` 在安装时将运行目录设为实例目录。CosyLauncher 暴露运行目录策略 API，桌面当前默认沿用 Modded 隔离策略 |
| ForgeNewInstallTask、ForgeOldInstallTask、OptiFineInstallTask | 分离客户端副本、安装处理器和最终版本清单。文件替换按单文件提交，共享库没有跨文件回滚 |
| MojangJavaDownloadTask、ModrinthInstallTask、MultiMCModpackInstallTask | 使用运行时原始文件源，按客户端环境导入文件。MultiMC 自定义补丁、远程服务端整合包同步及多加载器组合未完整覆盖 |

当前实现尚未达到 HMCLCore 全部功能和历史版本的兼容性。桌面入口没有接入这些交互，实际授权、下载、安装和运行均未经验证。
