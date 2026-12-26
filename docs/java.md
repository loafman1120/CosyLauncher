# Java 版本选择

桌面版从本机选择 Java，找不到合适版本时不会自动下载。先检查游戏清单中的 `javaVersion` 和加载器要求，再对照下表。

| 游戏版本 | 清单未指定 Java 时的最低主版本 |
| --- | --- |
| 1.13 之前 | 无统一下限，默认优先 8 |
| 1.13 至 1.16.x | 8 |
| 1.17.x | 16 |
| 1.18 至 1.20.4 | 17 |
| 1.20.5 至 26.1 之前 | 21 |
| 26.1 起 | 25 |

从 1.7.10 起，清单声明优先于表中推断。早期 Forge 可能需要 Java 7。旧 LaunchWrapper 和 Linux x64 上的旧版原版有 Java 8 上限，清单明确声明更高版本时取消上限。Cleanroom 不受 Linux 上限限制，1.12.2 的 Cleanroom 0.5.0-alpha 起需要 Java 25，之前需要 21。

## 本机查找与选择

启动器会扫描已登记的 Java Home、环境变量、系统和用户目录、Windows JavaSoft 注册表及本地应用数据目录下的 `CosyLauncher/java`。外部 Java Home 的登记文件为 `homes.json`。

启动器先排除版本或平台不匹配的候选，再依次比较兼容性警告数量、与推荐主版本的距离、补丁版本和路径。旧周快照缺少声明时按阶段估算。详见[选择规则](../crates/launcher-core/src/java/constraints.rs)及[边界测试](../crates/launcher-core/src/java/tests.rs)。

## 联网验证

以下测试会查询发行版目录并下载真实运行时，使用临时仓库，不执行下载的 Java。

~~~sh
cargo test --lib -p launcher-core --locked java:: -- --ignored --nocapture
~~~
