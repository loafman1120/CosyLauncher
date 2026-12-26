# Microsoft 登录配置与排查

项目已在 [Cargo 配置](../.cargo/config.toml) 中设置公共客户端 ID。在项目根目录运行 `cargo run --locked -p desktop` 即可使用默认配置。自行注册应用时再按下文配置客户端 ID。

## 添加与切换账号

1. 在启动页选择「正版」。首次登录时点击「登录」。添加其他账号时，先在列表中选择「添加新账号」，再点击「登录」。
2. 在浏览器输入本次「登录 Minecraft」弹窗中的设备码，确认应用名称和权限。可在弹窗中点击「重新打开网页」或「复制代码」。设备码过期后重新发起登录。
3. 从账号列表选择已保存的角色。用拥有 Java 版权益的账号启动游戏，核对游戏内身份。缺少 Xbox 档案时先登录 Xbox 完成设置，缺少 Java 角色时到 Minecraft 官网创建角色。

切换到「离线」会保留授权。重启时，正版模式会尝试恢复所选账号，离线模式会等到切回正版再恢复。正版认证失败不会自动使用离线身份启动。

## 本地记录与恢复

同一客户端 ID 可保存多个角色。用户本地配置目录下的 `CosyLauncher/microsoft-accounts-{客户端 ID}.json` 保存格式版本、当前角色 UUID、模式和角色列表（UUID 与名称）。Windows 默认目录为 `%LOCALAPPDATA%\CosyLauncher`。

刷新令牌保存在系统凭据库。Windows 凭据在支持漫游的环境中可能同步。在共享电脑上使用后，请对自己的账号执行「忘记账号」并确认成功。其他角色的记录会保留。该操作不会退出浏览器或撤销微软端授权。

凭据库写入失败时仅保留当前会话。凭据库不可用时请先解锁，首次初始化失败可能需要重启启动器。网络异常可重试，缺少凭据或授权失效时需要重新登录。若删除失败，请重试删除，删除标记写入后不会自动恢复。

可用 `cargo test -p launcher-core --locked system_keyring_round_trip -- --ignored` 验证系统凭据库读写。测试会在真实凭据库中写入并删除随机标识的合成数据，不使用真实账号。

## 注册公共客户端

1. 打开 [Microsoft Entra 管理中心](https://entra.microsoft.com/)，进入「标识 → 应用程序 → 应用注册 → 新注册」。也可以直接访问 [Azure 应用注册](https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade)。需要有允许注册应用的 Entra 目录。如果没有注册权限，请联系目录管理员。
2. 名称填 `CosyLauncher`。受支持的账户类型选「仅个人 Microsoft 帐户」，或选择同时支持个人 Microsoft 账号和组织账号的选项。代码使用 `consumers` 端点。设备码流程可留空重定向 URI。
3. 注册后从「概述」复制 **应用程序(客户端) ID**，格式为带连字符的 UUID。目录 ID、对象 ID 均不可用于此处。
4. 进入「身份验证」的高级设置，开启「允许公共客户端流」并保存。无需创建客户端密码。桌面版请求 `XboxLive.signin offline_access`，后者用于续期。无需为此授予额外的 Microsoft Graph 通讯录、邮件或文件权限。
5. 参阅 [Microsoft 应用注册说明](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app) 和 [设备授权流程](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code)。

## 确认 Minecraft Java API 访问资格

在 [Minecraft 帮助中心](https://help.minecraft.net/hc/en-us/articles/16254801392141) 查找 **Java Edition Game Service API Review or Application Process**。如链接变更，在 [帮助中心首页](https://help.minecraft.net/) 搜索标题。按官方当前提供的入口提交或查询申请。提前准备应用名称、上一步的客户端 ID、项目说明、实际项目链接和联系邮箱。审核入口、开放状态及所需材料以官方页面为准。

用途说明可按实际情况填写：

> CosyLauncher is a desktop launcher for Minecraft Java Edition. Players sign in using the Microsoft device authorization flow. The launcher uses Xbox Live and Minecraft Services to retrieve the player's Java profile, check entitlement when needed, and start the game locally. The launcher stores the Microsoft refresh token in the operating system credential store for automatic sign-in. It does not collect Microsoft passwords.

完成 Microsoft 授权只代表通过其中一步。若出现 `Minecraft 登录被拒绝（403）`，说明 Microsoft 和 Xbox 登录已经成功，Minecraft 服务拒绝了当前应用的 `login_with_xbox` 请求。请确认提交 Minecraft Java API 审核的客户端 ID 与启动器当前使用的客户端 ID 完全一致。仅开启 Azure 公共客户端流不能替代该审核。单个 403 不能证明玩家未购买。

### 如何定位 403

| 提示中的阶段 | 优先核对 |
| --- | --- |
| Microsoft 设备码、设备授权或续期 | 个人账号支持、公共客户端流、网络访问策略 |
| Xbox Live 或 XSTS | Xbox 档案、账号限制及网络访问策略 |
| Minecraft 登录 | 应用实际使用的客户端 ID 是否与 Java API 审核记录一致，确认该应用的服务访问资格 |
| Minecraft 商店权益、角色或许可 | 该次请求已经取得 Minecraft 令牌。核对相应服务状态、应用权限与网络访问策略 |

排查时只需要提供失败阶段和状态码。不要提供验证码、令牌、原始响应或完整启动命令。

## 配置和运行

若遇到 AADSTS70002，请在应用注册的身份验证设置中开启公共客户端流并保存。

申请新应用时，表单中的 Directory (Tenant) ID 需要填写同一应用「概述」中的「目录（租户）ID」。客户端 ID 和租户 ID 要分别填写。仅在需要覆盖默认客户端 ID 时执行以下命令。

```powershell
$env:COSY_MICROSOFT_CLIENT_ID = "填入应用程序客户端ID"
cargo run --locked -p desktop
```

已构建时也可从同一终端运行 `.\target\debug\desktop.exe`。该环境变量只影响当前终端及其子进程。需要分发时，在设置变量后运行 `cargo build --release --locked -p desktop`，客户端 ID 将编入应用，运行时同名变量优先。客户端 ID 可公开，切勿填入密钥或用户令牌。
