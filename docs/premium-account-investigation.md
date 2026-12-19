# 正版账号功能调查与实现方案

> 本文记录接入前的调查与后续规划。桌面版已接入本次会话登录、模式切换和正版启动。配置与实际行为见[正版登录配置](microsoft-setup.md)。记住账号和重启恢复仍属后续规划。

本文结合项目文档、当前 `launcher-core` 实现、HMCLCore 参考代码和 crates.io 上的 Rust 库，说明正版账号从登录到启动的完整链路。

## 结论

项目的 Microsoft 认证核心已有代码实现，尚未用真实账号验证，当前缺口在桌面端接入、账号状态持久化、错误呈现、角色管理和皮肤资料。建议继续使用项目现有的 `Microsoft` 服务作为认证边界，不直接替换为第三方高层账号库。`oauth2` 可用于重构 OAuth 请求，`open` 可用于打开设备验证页面，`keyring` 和 `zeroize` 应继续保留。

## 认证链路

正版登录需要经过以下步骤。

1. 使用已注册的 Microsoft 公共客户端 ID 请求设备码，作用域为 `XboxLive.signin offline_access`。
2. 在桌面端显示 `verification_uri` 和 `user_code`，并用 `open` 打开验证地址。用户完成登录后，后台按服务端间隔轮询令牌接口。
3. 将 Microsoft access token 换成 Xbox Live 用户令牌，再换成 XSTS 令牌。读取 XSTS 用户哈希。当前代码在缺少 xid 时传空串，需用真实账号核对新版启动参数。
4. 用 `XBL3.0 x=<uhs>;<xsts-token>` 调用 Minecraft `login_with_xbox`，得到 Minecraft access token。
5. 请求 `entitlements/mcstore`，当前代码仅检查 HTTP 状态。随后从 `minecraft/profile` 取得角色 UUID 和名称。仅当角色接口返回 404 时查询 `entitlements/license`。有效列表含 `game_minecraft` 表示有许可但未建角色，否则提示缺少许可。建议将字段缺失、响应格式错误、403 和网络故障单独报告，避免误判为未购买。
6. 角色资料成功后生成启动参数，包括 `auth_player_name`、无连字符 UUID、Minecraft access token、`user_type=msa`、`clientid` 和 `auth_xuid`。
7. access token 只保留短期会话。用户选择记住账号时，仅把 refresh token 放入系统凭据库。下次启动按客户端 ID 和角色 UUID 取出 refresh token 并重复第 3 至 6 步。

当前 [account.rs](../crates/launcher-core/src/account.rs) 已实现上述网络交换、凭据操作与参数生成。浏览器打开、登录展示和重启恢复仍需桌面端调度。核心已支持设备码轮询，并对取消、设备码过期、授权拒绝、XSTS 错误、缺少购买资格和未创建角色进行了区分。HMCL（提交 `2ab99ebef`）的对应参考为 `HMCLCore/src/main/java/org/jackhuang/hmcl/auth/microsoft/MicrosoftService.java`。

HMCL 还把常见 XSTS `XErr` 单独解释为缺少 Xbox 账号（2148916233）和儿童账号限制（2148916238）。当前 Rust 层保留数值错误，桌面层应在收到这些数值时给出对应的处理建议，同时保留未知数值以便诊断。

## 接入前的项目缺口

- `apps/desktop/src/game.rs` 仍固定调用 `Account::offline`，正版账号尚未进入启动请求。
- 登录页需要保存账号列表、当前角色和登录中状态，并把取消令牌连接到设备码轮询。
- 需要提供刷新、删除凭据和重新选择角色的操作。启动前应检查会话过期并刷新。
- `minecraft/profile` 的皮肤和披风尚未建模。皮肤上传属于独立功能，不能由登录自动推断。
- Microsoft 登录、刷新、凭据库不可用和启动参数生成均缺少独立测试。
- 目前客户端 ID 由调用方传入。发布配置必须使用已在 Microsoft 门户注册的公共客户端 ID，不能在代码中伪造或记录令牌。

## 发布前验证

为 CosyLauncher 注册支持个人 Microsoft 账号的公共客户端，启用设备码所需的公共客户端流。桌面包只配置自己的客户端 ID，无需分发客户端密钥。参照 [Microsoft 设备码说明](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code) 和 [Minecraft Java API 接入公告](https://help.minecraft.net/hc/en-us/articles/16254801392141)，核实当前申请要求和该 ID 的访问权限。先用具备 Java 权益的账号验证从登录到读取角色的全过程。仅能取得 Microsoft 令牌时，仍无法确认 Minecraft 服务可用。项目文档没有提供获批证明。

## Rust 库调查

| 库 | 能力 | 许可与适配 | 建议 |
| --- | --- | --- | --- |
| `minecraft-auth 0.1.1` | 设备码、WebView、Microsoft/Xbox/Minecraft 分步认证、懒刷新、JSON 会话 | LGPL-3.0-or-later，依赖 reqwest 0.13，与当前 0.12 客户端类型不兼容 | 可作原型或对照测试。正式集成前需评估 LGPL 发布义务和数据模型迁移 |
| `azalea-auth 0.17.0+mc26.4` | Mojang Authlib 风格登录、设备码和缓存 | MIT，默认使用 ~/.minecraft/azalea-auth.json 文件缓存 | 可作为 MIT 许可的备用方案。接入需禁用文件缓存并对接系统凭据库 |
| `oauth2 5.0` | 类型化 OAuth2、设备码和 PKCE 请求 | MIT/Apache-2.0 | 可替换现有手写 OAuth 请求。它不会实现 Xbox、XSTS 或 Minecraft Profile |
| `reqwest 0.12` | HTTPS、JSON、超时、Rustls | MIT/Apache-2.0 | 继续复用现有客户端，并保持 HTTPS、超时和禁止自动重定向 |
| `keyring 4` | Windows、macOS、Linux 系统凭据库 | MIT/Apache-2.0 | 继续使用。桌面环境没有凭据服务时应给出可恢复错误 |
| `zeroize 1` | 令牌离开作用域时清零 | MIT/Apache-2.0 | 继续用于 access token、refresh token 和设备码 |
| `open 5` | 调用系统默认浏览器 | MIT | 作为设备码页面的便捷打开动作，失败时仍显示 URL 和用户码 |
| `wiremock 0.6` | HTTP mock server | MIT/Apache-2.0 | 为每个认证阶段和错误响应写隔离测试 |

参考 [minecraft-auth](https://docs.rs/crate/minecraft-auth/0.1.1)、[azalea-auth](https://docs.rs/crate/azalea-auth/0.17.0+mc26.4)、[oauth2](https://docs.rs/oauth2/5.0.0/oauth2/)、[keyring](https://docs.rs/keyring/4.2.0/keyring/)、[open](https://docs.rs/open/5.4.5/open/) 和 [wiremock](https://docs.rs/wiremock/0.6.5/wiremock/)。候选库按发布包和文档比较，未做集成试跑。

## 接入顺序

1. 把 `Request` 的 `player` 替换为已解析的 `Account`，或在桌面层先解析账号 ID，再由核心刷新会话。
2. 增加 `AccountStore`，只存非敏感元数据；refresh token 继续由 `keyring` 管理。JSON 中不得出现 access token 或 refresh token。
3. 由账号索引列出已记住的账号，接入现有 `Microsoft::refresh` 和 `forget`，以及设备码登录的进度事件。
4. 将账号错误映射为可操作文案。购买资格缺失、Xbox 家庭账户限制、没有 Java 角色和网络失败需要分别处理。
5. 为成功链路、授权等待、取消、过期、XSTS `XErr`、无购买资格、无角色和凭据库失败增加 mock 测试。
6. 最后加入皮肤读取和上传 API。启动功能只依赖角色 UUID、名称和令牌，皮肤失败不应阻止游戏启动。

## 启动与异常处理

- [session.rs](../apps/desktop/src/ui/session.rs) 当前只传演示昵称。建议按账号类型和稳定标识选择会话，禁止用显示名或 `user_type` 推断登录模式，当前离线账号同样会生成 `msa`。正版失败时保持原选择，避免静默切换离线 UUID。
- 按[架构](architecture.md)由 GPUI 管理请求编号，Tokio 执行登录。同一账号合并并发刷新，切换账号后忽略迟到结果。取消时还需处理已开始的凭据写入，避免删除后重新写回。
- [Installer::prepare](../crates/launcher-core/src/install.rs) 先修复文件，后调用 `Account::parameters`。保留最后一次过期检查，若修复期间失效，建议在修复完成后刷新一次并重新生成计划。未记住且没有可用刷新凭据时要求重新授权。认证失败应单独映射，避免落入 `Failure::Files`。
- 区分刷新授权失效、凭据不存在、凭据服务锁定和临时断网。仅在授权失效或缺失时要求重新登录。凭据库不可用时可提供仅本次使用，禁止明文回退。验证刷新返回不同 UUID 时拒绝覆盖，以及令牌轮换后重启恢复。
- 测试可注入传输层和内存凭据库，生产继续限制 HTTPS 并拒绝重定向。覆盖等待、降速、取消、许可列表损坏、角色不匹配、启动参数脱敏及修复中会话过期。三端另测 Windows Credential Manager、macOS Keychain 和 Linux Secret Service。

## 规范与安全边界

启动页的“正版 / 离线”切换应对应真实账号状态。离线账号仍使用 `OfflinePlayer:<name>` UUID 规则。[UI 参考](ui/launch.md)仅记录了入口和已登录展示，最终设计待确认，未确认登录弹窗、账号列表和错误弹窗，因此这些界面应在规范补充后实现。认证日志必须排除令牌、完整启动参数、设备码和个人资料原文。

## 长期验收标准

- 新账号完成设备码登录后能以返回的 Java 角色启动目标版本。
- 重启应用后能从系统凭据库刷新并启动，无需再次登录。
- 取消、过期、无购买资格、无角色和网络错误均能回到可操作状态。
- 离线账号流程和现有安装、修复、启动流程保持兼容。
- Windows、macOS、Linux 均验证系统凭据库和默认浏览器行为。
