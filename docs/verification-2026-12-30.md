# 验证记录（2026-12-30）

验证基线：`f3d7dde3700096efd9cc1001be056b6b10e1da13` 加本次未提交的 CI / Docker 测试修改。本次没有推送代码或触发远端工作流。

环境：Windows，Rust 1.93.1（MSVC），Node.js 20.20.2，Docker Engine 29.6.1（Linux containers）。CI 使用 Ubuntu、Node.js 22、Rust 1.93.1；本地结果不等同于这些 runner 上的结果。

| 检查 | 实际结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --offline --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --offline --locked` | 9 个类型导出测试、15 个集成测试通过，0 失败 |
| `npm run build:frontend` | 管理端 TypeScript / Vite 构建、大屏构建通过 |
| `npm run test:e2e` | 4/4 通过，Playwright 报告总耗时 29.8 秒 |
| `docker build -t teaching-screen-test .` | Rust 1.93.1-bookworm 测试镜像构建通过 |
| `node scripts/docker-smoke.mjs` | 重启、停服备份、完整性校验、独立空卷恢复及恢复后 HTTP 校验通过 |

Docker 测试实际上传 PDF 并创建班级、项目；停止源容器后备份，再恢复到另一个空卷。恢复容器只挂载恢复卷，验证班级/项目记录、PDF 下载逐字节相等、Range 请求返回 206 和正确前缀、旧会话返回 401、新登录成功。所有测试容器和卷使用唯一名称，结束后清理，不使用业务数据库。已复验最终逐字节断言版本。

前端仍有大包警告和 Browserslist 数据过期提醒，构建没有因此失败。本次没有测量生产启动延迟、保存到大屏刷新延迟、吞吐量或并发负载性能，不能据此判定性能验收通过。

## Actions 证据与后续 CI

- [工作流入口](https://github.com/jingxing12320/teaching-screen-system/actions/workflows/checks.yml)
- [已核实的历史运行 #52240970853](https://github.com/jingxing12320/teaching-screen-system/actions/runs/52240970853)：结论为 **failure**，失败步骤是 `cargo clippy --locked --all-targets -- -D warnings`，对应上述基线提交。
- 本次改动尚未提交或推送，没有对应的新 Actions 成功链接。需推送后再补充实际运行链接及结果。

新工作流拆成 `backend`、`frontend`、`e2e`、`docker` 四个 job。后端和 Docker 使用固定 Rust 1.93.1；前端产物通过 artifact 传递给浏览器测试。浏览器测试依赖后端检查和前端构建，其余检查可独立定位失败。Docker 测试使用无网络隔离容器。
