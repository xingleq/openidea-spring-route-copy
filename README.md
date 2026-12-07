# Spring Route Copy

在 OpenIDEA 的 Java 编辑器里，将光标所在 Spring MVC 方法的完整映射路径复制到剪贴板。插件标识为 `xingleq.spring-route-copy`。

## 本地试用

1. 在 OpenIDEA 的「设置 → 插件」中，从齿轮菜单选择从磁盘安装插件，选中 `xingleq.spring-route-copy-0.1.2.oiplugin`。
2. 打开 Java Controller，点击方法映射注解（如 `@PostMapping`）所在行左侧的复制图标。
3. 也可以把光标放在方法内，右键选择 **Copy Spring Route**。也可以在「设置 → 快捷键」中搜索该命令，为它绑定自己的快捷键。

例如，类上的 `@RequestMapping("/api/orders")` 和方法上的 `@GetMapping("/{id}")` 会复制 `/api/orders/{id}`。如果一个方法对应多个路径，命令会列出所有组合供选择。取消选择时会保留剪贴板原有内容。

## 支持范围

- Java 源码中的 Spring `@RequestMapping`、`@GetMapping`、`@PostMapping`、`@PutMapping`、`@PatchMapping` 和 `@DeleteMapping`。
- 支持直接字符串、`value`、`path`、多行注解、路径数组，以及当前类或接口中直接声明的映射。类路径和方法路径会在边界处补齐或合并斜杠。
- 输出源码中的映射模板，保留 `{id}` 等路径变量。域名、端口、网关前缀和运行时配置不属于复制内容。
- 首版仅解析当前编辑器中的 Java 文本。常量与拼接表达式会提示无法解析。继承映射、自定义组合注解及 Kotlin 暂不支持。多光标时使用第一处选区的起点。

## Permissions

`editor.read` reads the active buffer and caret, including unsaved edits. `clipboard` writes the selected path when the command runs. All parsing runs locally.

## Build and verify

The plugin targets OpenIDEA 0.1.58 (plugin API 1.21) and uses the Java grammar from Tree-sitter. Use a Rust toolchain with the `wasm32-wasip2` target, a host C compiler for tests, WASI SDK 34 for the Java grammar, and the OpenIDEA 0.1.58 plugin CLI.

```sh
rustup target add wasm32-wasip2
cargo test --locked
export WASI_SDK_PATH=/absolute/path/to/wasi-sdk
export CC_wasm32_wasip2="$WASI_SDK_PATH/bin/clang"
export AR_wasm32_wasip2="$WASI_SDK_PATH/bin/llvm-ar"
cargo build --locked --release --target wasm32-wasip2
mkdir -p dist
cp target/wasm32-wasip2/release/openidea_spring_route_copy.wasm dist/plugin.wasm
openidea-plugin check .
openidea-plugin pack .
openidea-plugin check xingleq.spring-route-copy-0.1.2.oiplugin
```

[OpenIDEA plugin SDK](https://github.com/l0ng-ai/openidea/blob/v0.1.58/plugins/README.md) · [Community registry](https://github.com/l0ng-ai/openidea-plugins)

