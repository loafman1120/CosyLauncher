# 正版账号功能调查与实现方案

> 运行、权限和故障处理见[正版登录配置](microsoft-setup.md)。已接入桌面端，真实账号与跨平台验证仍待完成。

## 已确认的登录行为

默认记住单个正版账号。切离线保留授权，上次为正版时重启自动恢复。用户可在账号区忘记账号后换号。恢复和续期沿用现有状态区，失败时显示原因和重试操作。

## 认证链路

正版登录需要经过以下步骤。

1. 使用已注册的 Microsoft 公共客户端 ID 请求设备码。桌面端通过 `begin()` 申请 `XboxLive.signin offline_access`。
2. 在桌面端显示 `verification_uri` 和 `user_code`，并通过 GPUI 打开系统浏览器。用户完成登录后，后台按服务端间隔轮询令牌接口。
3. 将 Microsoft access token 换成 Xbox Live 用户令牌，再换成 XSTS 令牌。读取 XSTS 用户哈希。当前代码在缺少 xid 时传空串，需用真实账号核对新版启动参数。
4. 用 `XBL3.0 x=<uhs>;<xsts-token>` 调用 Minecraft `login_with_xbox`，得到 Minecraft access token。
5. 请求 `entitlements/mcstore`，当前代码仅检查 HTTP 状态。随后从 `minecraft/profile` 取得角色 UUID 和名称。仅当角色接口返回 404 时查询 `entitlements/license`。有效列表含 `game_minecraft` 表示有许可但未建角色，否则提示缺少许可。建议将字段缺失、响应格式错误、403 和网络故障单独报告，避免误判为未购买。
6. 角色资料成功后生成启动参数，包括 `auth_player_name`、无连字符 UUID、Minecraft access token、`user_type=msa`、`clientid` 和 `auth_xuid`。
7. access token 只保留短期会话。默认仅把 refresh token 放入系统凭据库。下次启动按客户端 ID 和角色 UUID 取出 refresh token 并重复第 3 至 6 步。

当前 [account.rs](../crates/launcher-core/src/account.rs) 已实现上述网络交换、凭据操作与参数生成。核心已支持设备码轮询，并对取消、设备码过期、授权拒绝、XSTS 错误、缺少购买资格和未创建角色进行了区分。HMCL（提交 `2ab99ebef`）的对应参考为 `HMCLCore/src/main/java/org/jackhuang/hmcl/auth/microsoft/MicrosoftService.java`。

HMCL 还把常见 XSTS `XErr` 单独解释为缺少 Xbox 账号（2148916233）和儿童账号限制（2148916238）。当前 Rust 层保留数值错误，桌面层已针对这两个数值给出处理建议。

## 持久化与恢复要求

依据[项目架构](architecture.md)、[微软设备码流程](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code)和[刷新令牌说明](https://learn.microsoft.com/en-us/entra/identity-platform/refresh-tokens)，建议采用以下边界。

| 位置 | 内容和约束 |
| --- | --- |
| 启动器用户配置 | 文件名按客户端 ID 隔离，带格式版本的 JSON 只记录角色 UUID 和模式。显示名从服务器重新获取 |
| 系统凭据库 | 沿用服务名 `CosyLauncher/Microsoft/{client_id}`，条目名为角色 UUID，仅存 Microsoft refresh token。运行时覆盖客户端 ID 后禁止跨应用复用 |
| 进程内 | 设备码、Microsoft、Xbox、XSTS 和 Minecraft 短期令牌及会话到期时间。禁止写入配置、日志或崩溃报告。不要序列化进程内的 `Instant` |

凭据库的 crate 选型、Windows 本机保存、兼容与异常处理详见[系统凭据库读写调查](credential-storage.md)。

### 生命周期与验收用例

1. **首次保存**。校验角色与启动凭据后，以离线模式原子写入初始索引，保存刷新令牌后再切换为正版模式。写入失败时提示仅本次使用，禁止明文回退。损坏或未知版本的索引不得静默覆盖。
2. **重启恢复**。读取索引后在线刷新，重新完成 Xbox、XSTS、Minecraft 和角色查询。成功后才可正版启动，不弹浏览器。UUID 不符时拒绝使用和覆盖。恢复期间禁止重复启动。
3. **续期**。沿用核心提前 60 秒判过期的规则。刷新返回新 refresh token 时替换旧值，没有新值时保留原值。微软说明换新不会自动撤销旧值。验证轮换后再次重启可用，下游服务失败或取消时不主动清空原凭据。
4. **异常恢复**。凭据不存在或刷新明确返回 `invalid_grant` 时引导重新授权。凭据库锁定、断网、超时、限流和服务故障保留索引与凭据并允许重试。403 单独报告访问被拒绝。禁止失败后自动改用离线身份或反复打开浏览器。
5. **切换与移除**。切离线保留正版授权。关闭应用清空内存会话。忘记账号应停止恢复、清除本地会话、删除系统凭据和索引，重复删除视为成功。删除失败保留可重试记录并禁用自动恢复，重启也不能自动登录。忘记本机账号不会退出系统浏览器或撤销微软端授权。

### HMCL 对照

只读参考 HMCL `2ab99ebef`。HMCLCore 的 `MicrosoftAccountFactory.fromStorage` 和 `MicrosoftSession` 分开读取角色元数据与私有会话，后者包含访问令牌和刷新令牌。`MicrosoftAccount` 校验会话并在需要时调用 `MicrosoftService.refresh` 重建认证链。桌面端 `setting/Accounts.java` 通过账号 ID 恢复选择。CosyLauncher 可沿用稳定标识与刷新流程，按本项目约定只持久化刷新令牌，因此冷启动无法仅靠本地缓存完成正版认证。

## 发布前验证

为 CosyLauncher 注册支持个人 Microsoft 账号的公共客户端，启用设备码所需的公共客户端流。桌面包只配置自己的客户端 ID，无需分发客户端密钥。参照 [Microsoft 设备码说明](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code) 和 [Minecraft Java API 接入公告](https://help.minecraft.net/hc/en-us/articles/16254801392141)，核实当前申请要求和该 ID 的访问权限。先用具备 Java 权益的账号验证从登录到读取角色的全过程。仅能取得 Microsoft 令牌时，仍无法确认 Minecraft 服务可用。项目文档没有提供获批证明。

## Rust 库调查

| 库 | 能力 | 许可与适配 | 建议 |
| --- | --- | --- | --- |
| `minecraft-auth 0.1.1` | 设备码、WebView、Microsoft/Xbox/Minecraft 分步认证、懒刷新、JSON 会话 | LGPL-3.0-or-later，依赖 reqwest 0.13，与当前 0.12 客户端类型不兼容 | 可作原型或对照测试。正式集成前需评估 LGPL 发布义务和数据模型迁移 |
| `azalea-auth 0.17.0+mc26.4` | Mojang Authlib 风格登录、设备码和缓存 | MIT，默认使用 ~/.minecraft/azalea-auth.json 文件缓存 | 可作为 MIT 许可的备用方案。接入需禁用文件缓存并对接系统凭据库 |
| `oauth2 5.0` | 类型化 OAuth2、设备码和 PKCE 请求 | MIT/Apache-2.0 | 可替换现有手写 OAuth 请求。它不会实现 Xbox、XSTS 或 Minecraft Profile |
| `reqwest 0.12` | HTTPS、JSON、超时、Rustls | MIT/Apache-2.0 | 继续复用现有客户端，并保持 HTTPS、超时和禁止自动重定向 |
| `keyring 4` | Windows、macOS、Linux 系统凭据库 | MIT/Apache-2.0 | 保留 `v1` 便捷封装及原有文本凭据格式 |
| `zeroize 1` | 令牌离开作用域时清零 | MIT/Apache-2.0 | 继续用于 access token、refresh token 和设备码 |
| `open 5` | 调用系统默认浏览器 | MIT | 作为设备码页面的便捷打开动作，失败时仍显示 URL 和用户码 |
| `wiremock 0.6` | HTTP mock server | MIT/Apache-2.0 | 为每个认证阶段和错误响应写隔离测试 |

参考 [minecraft-auth](https://docs.rs/crate/minecraft-auth/0.1.1)、[azalea-auth](https://docs.rs/crate/azalea-auth/0.17.0+mc26.4)、[oauth2](https://docs.rs/oauth2/5.0.0/oauth2/)、[keyring](https://docs.rs/keyring/4.2.0/keyring/)、[open](https://docs.rs/open/5.4.5/open/) 和 [wiremock](https://docs.rs/wiremock/0.6.5/wiremock/)。候选库按发布包和文档比较，未做集成试跑。

## 实现与测试

- [LoginStore](../crates/launcher-core/src/account/saved.rs) 管理单账号索引和恢复流程。测试通过临时目录及模拟写入、删除、刷新来验证重启、续期、角色不匹配、令牌轮换和删除中断。可用 `cargo test -p launcher-core --locked system_keyring_round_trip -- --ignored` 单独验证真实系统凭据库，使用随机客户端和角色 UUID 及合成数据。
- [登录状态](../apps/desktop/src/ui/login.rs) 串行执行当前进程的登录操作，切换模式时取消旧计时器并忽略迟到结果。多个启动器进程之间没有互斥。
- [启动调度](../apps/desktop/src/ui/session.rs) 在启动前检查过期。若修复文件期间过期，自动续期并用原启动请求重试一次。已启动的游戏进程不会被注入新令牌。

## 长期验收标准

- 新账号完成设备码登录后能以返回的 Java 角色启动目标版本。
- 重启应用后能从系统凭据库刷新并启动，无需再次登录。
- 取消、过期、无购买资格、无角色和网络错误均能回到可操作状态。
- 离线账号流程和现有安装、修复、启动流程保持兼容。
- Windows、macOS、Linux 均验证系统凭据库和默认浏览器行为。
