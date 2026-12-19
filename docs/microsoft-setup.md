# CosyLauncher 正版登录配置

当前桌面版使用 Microsoft 设备码登录，仅保留本次启动器会话。应用退出后重新登录，系统浏览器仍可能记住 Microsoft 账号。切换离线模式会保留当前正版会话。登录取消或失败不会自动用离线身份启动游戏。

## 1. 注册公共客户端

1. 打开 [Microsoft Entra 管理中心](https://entra.microsoft.com/)，进入「标识 → 应用程序 → 应用注册 → 新注册」。也可以直接访问 [Azure 应用注册](https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade)。需要有允许注册应用的 Entra 目录。如果没有注册权限，请联系目录管理员。
2. 名称填 `CosyLauncher`。受支持的账户类型选「仅个人 Microsoft 帐户」，或选择同时支持个人 Microsoft 账号和组织账号的选项。代码使用 `consumers` 端点。设备码流程可留空重定向 URI。
3. 注册后从「概述」复制 **应用程序(客户端) ID**，格式为带连字符的 UUID。目录 ID、对象 ID 均不可用于此处。
4. 进入「身份验证」的高级设置，开启「允许公共客户端流」并保存。无需创建客户端密码。当前桌面版只请求 `XboxLive.signin`。无需为此授予额外的 Microsoft Graph 通讯录、邮件或文件权限。
5. 参阅 [Microsoft 应用注册说明](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app) 和 [设备授权流程](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code)。

## 2. 确认 Minecraft Java API 访问资格

在 [Minecraft 帮助中心](https://help.minecraft.net/hc/en-us/articles/16254801392141) 查找 **Java Edition Game Service API Review or Application Process**。如链接变更，在 [帮助中心首页](https://help.minecraft.net/) 搜索标题。按官方当前提供的入口提交或查询申请。提前准备应用名称、上一步的客户端 ID、项目说明、实际项目链接和联系邮箱。审核入口、开放状态及所需材料以官方页面为准。

用途说明可按实际情况填写：

> CosyLauncher is a desktop launcher for Minecraft Java Edition. Players sign in using the Microsoft device authorization flow. The launcher uses Xbox Live and Minecraft Services to retrieve the player's Java profile, check entitlement when needed, and start the game locally. This version keeps the session in memory and does not collect Microsoft passwords.

完成 Microsoft 授权只代表通过其中一步。若后续访问被拒绝，核对申请使用的 ID、当前运行的 ID、Xbox 账号状态和服务权限。单个 403 不能证明未获批，也不能证明玩家未购买。

## 3. 配置和运行

项目的 `.cargo/config.toml` 已配置 CosyLauncher 公共客户端 ID。在项目根目录执行 `cargo run --locked -p desktop` 即可。若遇到 AADSTS70002，请在应用注册的身份验证设置中开启公共客户端流并保存。

申请新应用时，表单中的 Directory (Tenant) ID 需要填写同一应用「概述」中的「目录（租户）ID」。客户端 ID 和租户 ID 要分别填写。仅在需要覆盖默认客户端 ID 时执行以下命令。

```powershell
$env:COSY_MICROSOFT_CLIENT_ID = "填入应用程序客户端ID"
cargo run --locked -p desktop
```

已构建时也可从同一终端运行 `.\target\debug\desktop.exe`。该环境变量只影响当前终端及其子进程。需要分发时，在设置变量后运行 `cargo build --release --locked -p desktop`，客户端 ID 将编入应用，运行时同名变量优先。客户端 ID 可公开，切勿填入密钥或用户令牌。

## 4. 验证

1. 在启动页点击「正版」。若浏览器未打开，点击左栏地址或手动访问 [Microsoft 设备登录](https://www.microsoft.com/devicelogin)。只输入自己刚在启动器中发起的设备码，确认应用名称和权限。
2. 使用拥有 Java 版权益并已创建角色的个人账号登录。启动器显示正确的 Java 角色名后，选中已安装版本并启动，验证游戏内身份。
3. 切换「离线」再切回「正版」应恢复当前角色。关闭启动器并重开后需重新授权。设备码失效可重试。若没有 Xbox 档案，请先登录 Xbox 完成设置。若尚无 Java 角色，请先到 Minecraft 官网创建。
4. 本地测试不访问真实 Microsoft 或 Minecraft 账号。联调时请勿分享验证码、令牌、完整启动命令或未脱敏的截图。
