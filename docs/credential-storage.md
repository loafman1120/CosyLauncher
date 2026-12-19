# 正版登录的系统凭据库读写调查

**已采用的方案**　保留 `keyring 4.2.0` 的 `v1` 便捷封装、`set_password` / `get_password` 和原有服务名。Windows 沿用默认 Enterprise 属性与文本长度限制。发生超限时提示用户，禁止明文回退。首次初始化失败可能需要重启进程。Windows 已使用随机条目和合成数据验证写入、覆盖、读取、删除及重复删除。未使用真实账号。当前配置见[正版登录配置](microsoft-setup.md)。

以下记录基于 [Cargo.lock](../Cargo.lock) 的原始方案评估。直接依赖平台后端及迁移二进制格式的建议未采用。

## 复用已有依赖

建议在 `launcher-core` 内直接依赖现有依赖树中的 `keyring-core 1.1.0`，按目标平台选择下表后端，替代 `keyring 4.2.0` 的 `v1` 便捷封装。保留 `zeroize 1.9.2`、Tokio 和现有错误体系。无需自写系统 API、加密文件或引入第二套密码管理库。

原因有两点。[v1 源码](https://docs.rs/crate/keyring/4.2.0/source/src/v1.rs)的 `Entry::new` 不接受 Windows 持久化选项，且用 `LazyLock<Result<()>>` 缓存首次初始化结果。若首次连接 Secret Service 失败，本进程重复调用仍会失败。直接使用 [keyring-core 的 Entry](https://docs.rs/keyring-core/1.1.0/keyring_core/struct.Entry.html) 可注入独立的 store，避免修改进程全局默认值。只缓存成功的初始化结果，服务断开时允许重建连接。

| 平台与锁定后端 | 已核实行为 | 建议 |
| --- | --- | --- |
| [Windows 1.1.0](https://docs.rs/windows-native-keyring-store/1.1.0/windows_native_keyring_store/) | 通用凭据默认 `Enterprise`，在支持用户配置漫游的环境可能跨机保存 | 用 `new_in_store_with_modifiers` 指定 `persistence=Local`。写入后验证属性。该选项针对当前用户在本机的后续登录，不代表所有本机用户共享 |
| [macOS 1.0.3](https://docs.rs/apple-native-keyring-store/1.0.3/apple_native_keyring_store/keychain/) | `keychain` 特性默认使用用户登录钥匙串 | 沿用相同后端。验证正式签名版本升级后读取、用户拒绝和钥匙串锁定 |
| [Linux 1.0.1](https://docs.rs/zbus-secret-service-keyring-store/1.0.1/zbus_secret_service_keyring_store/) | `crypto-rust`，通过 D-Bus 连接 Secret Service。默认新建到默认集合，查找可跨集合 | 保留该特性。服务缺失、解锁取消、同名多条目分别测试。匹配不唯一时禁止任选一条覆盖或删除 |

系统凭据库降低配置泄露风险，不能保证隔离同一用户权限下运行的所有程序。条目名和标签可能可见，继续使用规范化的客户端 UUID 和角色 UUID，避免写入邮箱、昵称或令牌。账号索引只接受已知格式，当前操作使用应用配置的客户端 ID，禁止从 JSON 接受任意凭据目标。

## Windows 长度与兼容性

[Windows 凭据规范](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw)和[后端校验代码](https://docs.rs/crate/windows-native-keyring-store/1.1.0/source/src/utils.rs)限制单条数据为 2560 字节。现有 `set_password` 使用 UTF-16LE，最多 1280 个 ASCII 字符。不能假设微软刷新令牌有固定长度。

建议新格式成对使用 `set_secret` 和 `get_secret`，保存原始 UTF-8 字节，在 Windows 可用满 2560 字节。超限时保留已有记录，报告无法记住，允许仅本次使用。禁止截断、拆散写入或明文回退。

切换前需兼容已调用核心 API 的用户。建议给新服务名增加版本段，保留旧服务名 `CosyLauncher/Microsoft/{client_id}` 的文本读取路径。仅在新条目不存在且没有删除标记时尝试旧条目。完成刷新和 UUID 校验，成功写入并核对新条目后才清理旧条目。清理失败需可重试。忘记账号时两种条目都要处理，防止旧记录恢复。更改 Windows 持久化选项不会撤回此前可能已漫游的副本。

## 实现边界

- **读取**。复用 `spawn_blocking`，在阻塞闭包内立即用 `Zeroizing` 包装返回值，再跨任务传递。只向认证模块提供刷新凭据。配置、GPUI 状态、诊断包和日志均不接收原始刷新令牌。
- **写入**。现有 `serde_json::Value` 加 `to_owned()` 会留下额外令牌副本。建议从响应中移动字符串并尽早包装，避免对含密数据派生可输出明文的 `Debug` 或序列化实现。`Zeroizing` 只能清理其拥有的缓冲区，无法保证 HTTP 库、系统服务或所有临时副本都已清零。
- **轮换与删除**。同一账号串行提交写入和删除。已开始的阻塞调用不会因取消等待而自动停止，锁要覆盖实际操作结束。忘记时先持久化禁止恢复的标记，作废旧请求，等待在途写入结束再删除。锁只在单进程有效，若支持多个启动器进程，还需协调索引与凭据写入。
- **日志**。`keyring-core` 的调试日志包含条目标识。`BadEncoding` 和 `BadDataFormat` 可携带原始字节。按变体转成不含原文的业务错误，敏感字节尽快清零。禁止直接打印底层错误、OAuth 响应或完整游戏命令。发布诊断过滤依赖调试日志。

| [底层错误](https://docs.rs/keyring-core/1.1.0/keyring_core/enum.Error.html) | 处理建议 |
| --- | --- |
| `NoEntry` | 读取时按迁移规则检查旧格式，确认缺失再要求登录。删除时视为已删除 |
| `NoStorageAccess`、`NoDefaultStore`、`PlatformFailure` | 保留数据，允许恢复服务或权限后重试。不能仅凭这几类错误断言用户拒绝或授权失效 |
| `Ambiguous` | 停止自动写入与删除，提示凭据冲突 |
| `TooLong`、`Invalid` | 区分容量超限和参数错误，不能反复触发网页登录 |
| 编码、格式及未知错误 | 保留条目，报告无法读取或操作失败，禁止静默覆盖 |

## 验证计划

1. 复用 [keyring-core::mock](https://docs.rs/keyring-core/1.1.0/keyring_core/mock/) 注入独立测试存储和单次错误。覆盖账号隔离、写入、读取、轮换、重复删除、取消后迟到写入、删除失败重启、迁移中断及日志脱敏。mock 不支持 Windows modifiers，无法验证平台持久化属性。
2. 平台集成测试仅用隔离的测试服务名、随机 UUID 和合成数据。跨进程验证读写删除，结束时只清理本次测试条目。Windows 另测文本 1280/1281 字符、字节 2560/2561、旧格式迁移和 Local 属性。macOS、Linux 按平台表验证。
3. 已通过 `cargo tree --locked` 和依赖源码核对三端选型。macOS 和 Linux 实机读写、真实账号联调和 RustSec 公告扫描仍待完成。
