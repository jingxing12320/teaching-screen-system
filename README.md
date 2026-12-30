# 教学大屏应用（Rust 后端）

后端使用 Rust / Axum / SQLite，管理端和大屏保留 React。旧 NestJS 实现已删除；运行后端不需要 Node.js。Node.js 仅用于前端开发和构建。

日常操作、账号登录、实验预约及备份恢复步骤见 [教学屏幕应用使用说明](教学屏幕应用使用说明.md)（更新于 2026-12-28）。`backend-rust/` 存放当前后端源码，`backend/` 存放仍在使用的运行数据和初始配置，不能作为旧代码删除。

## 启动

开发需要 Rust 1.93+、Node.js 20+。Windows 编译需要 MSVC C++ 构建工具；SQLite 随 Rust 依赖编译，无需另外安装。

在项目根目录执行：

```powershell
npm run setup
npm run dev
```

- 管理端：http://localhost:5173/admin
- 大屏：http://localhost:5174
- 后端：http://localhost:3000/health

`Ctrl+C` 结束本次开发服务。也可双击 `启动器.bat`，选择开发模式或仅启动后端。

## 构建与单端口运行

```powershell
npm run build
npm start
```

构建后访问管理端 http://localhost:3000/admin/、大屏 http://localhost:3000/screen/。Rust 同时提供 API、两个前端的静态文件和 SPA 路由回退，以及上传文件的范围请求，支持视频拖动播放。

已编译的后端也可以直接运行：

```powershell
.\target\release\teaching-screen-server.exe
```

部署时可将该可执行文件、`admin-frontend/dist`、`big-screen-frontend/dist`、`教学屏幕应用使用说明.md` 放入同一个应用目录。设置 `APP_ROOT` 指向此目录、`DATA_DIR` 指向数据目录；不需要安装 Node.js 或 Cargo。

## Docker 运行后端

启动 Docker Desktop 并使用 Linux containers。在项目根目录执行：

```powershell
docker compose up -d --build
docker compose ps
docker compose logs -f backend
```

首次构建会在镜像内下载 Rust 依赖并编译 Linux 可执行文件，本机无需安装 Rust 或 Node.js。Dockerfile 使用[多阶段构建](https://docs.docker.com/build/building/multi-stage/)，运行镜像只包含后端及运行依赖。

访问 http://localhost:3000/health 检查状态，业务 API 仍为 http://localhost:3000/api/labs 等。此镜像只包含后端，不包含两个前端页面；前端可继续在宿主机运行，原 Vite 代理仍指向 3000 端口。

Compose 默认将本机 `./backend/data` 挂载至容器 `/data`，复用现有 `app.db` 和 `uploads/`，重建/删除容器不会删除这个宿主机目录。首次启动还会从只读挂载的 `backend/screen-config.json` 导入旧大屏配置。启动前停止使用同一数据库的本机后端；若 3000 端口已占用，可更换宿主机映射端口：

```powershell
$env:BACKEND_PORT = "3001"
docker compose up -d --build
```

也可设置 `$env:BACKEND_DATA_DIR = "D:/teaching-screen-data"` 使用其他数据目录（复制数据库和 `uploads/` 到该目录）。这些环境变量由 Compose 在启动时读取，配置方式见 [Docker Compose 文档](https://docs.docker.com/compose/how-tos/environment-variables/envvars/)。镜像内部的 `PORT` 保持为 3000。

容器以 UID/GID `10001:10001` 运行。在 Linux 宿主机上，确保所挂载的数据目录对该用户可写；新建专用目录可运行 `sudo install -d -o 10001 -g 10001 ./backend/data`，迁入的数据库、上传子目录也需具备相应权限。

常用命令：

```powershell
docker compose restart backend  # 重启
docker compose down             # 停止并删除容器，保留宿主机数据
docker compose up -d --build    # 代码更新后重新构建并启动
```

如果希望容器同时提供已构建的前端，可在 Compose 的 `volumes` 中追加以下只读挂载，并先在宿主机执行 `npm run build:frontend`：

```yaml
      - ./admin-frontend/dist:/app/admin-frontend/dist:ro
      - ./big-screen-frontend/dist:/app/big-screen-frontend/dist:ro
```

重新创建容器后即可访问 `/admin/` 和 `/screen/`。

## 数据与配置

| 环境变量 | 默认值 / 用途 |
| --- | --- |
| `APP_ROOT` | 自动寻找应用根目录，用于前端静态文件、用户指南、旧配置导入 |
| `DATA_DIR` | 默认 `<应用根目录>/backend/data`，其中包含 `app.db` 和 `uploads/` |
| `DB_FILE` | 默认 `<DATA_DIR>/app.db`；指定后只改变数据库位置，不改变上传目录 |
| `NODE_ENV=production` | 未指定 `DATA_DIR` 时沿用旧后端的 `<用户目录>/TeachingScreen/data` |
| `HOST` | `0.0.0.0` |
| `PORT` | `3000` |
| `RUST_LOG` | `info` |

现有 `backend/data/app.db` 与上传文件可直接使用，保持原 TypeORM 表名、字段名和文件 URL。首次启动只创建缺失的表和默认配置，不清空已有数据，不覆盖用户公告。`backend/screen-config.json` 首次导入 SQLite 的 `figureConfig`；之后 `/api/settings/config` 的修改统一保存在数据库中。

切换正在运行的旧实例时，先停止旧后端，备份数据库、上传目录和 `screen-config.json`，然后让新后端使用同一数据位置。不要让两个后端同时服务同一套数据。数据库启用 WAL；在线备份应使用 SQLite backup / VACUUM INTO，或停服后复制数据库及相关文件。

## 已迁移模块

| 模块 | API 前缀 / 功能 |
| --- | --- |
| 项目 | `/api/projects`：增删改查、年份、批量导入、优秀项目、图片/PDF/视频、URL 修复、清理 |
| 班级 | `/api/classes`：增删改查、批量导入、清理、根据班级计算人数 |
| 实验室课表 | `/api/labs`：容量、周课表、整周替换、增量批量导入、dryRun、清理 |
| 对外课表 | `/api/lab-schedule`：日课表、周课表 |
| 配置 | `/api/config`、`/api/settings/config`：学期、调休、显示模式、图表、标题、刷新版本 |
| 公告 | `/api/announcement/banner` |
| 预约 | `/api/reservations`：活动发布、学生登录、投票、摇号、抢课、名单、个人结果、结束活动 |
| 大屏聚合 | `/api/render`：KPI、热力图、项目轮播、专业/课程/教师等统计及筛选 |
| 资源 | `/uploads/*`、`/api/user-guide`、`/health` |

还补齐了管理端原本调用、旧后端未实现的 `/api/configs/season`，保存后影响后端返回的节次时间。默认夏令时仍为每年 5 月 1 日至 10 月 7 日。

## 迁移中的行为修正

- 课表整周替换、投票替换、摇号和抢课使用事务，失败时回滚。抢课扣减名额与生成记录同时提交；拒绝重复预约、跨活动投票，重复志愿 ID 去重。
- 日期和课时参数做边界校验；课程不能延伸到第 8 节之后。课表展示使用真实节次时间和上海时区。
- 公告遵循 `visible`，重启不再覆盖自定义公告。大屏读取直接计算最新结果，不保留旧后端的 10 秒缓存。
- 上传采用流式写入，限制与原版一致：图片 5 MiB、PDF 20 MiB、视频 100 MiB。文件名包含项目 ID 和随机后缀，避免同名项目覆盖；旧 URL 继续可读。替换上传保留旧文件以避免破坏历史共享链接，可能留下不再引用的文件。
- 文件访问限定在上传目录内，拒绝目录穿越。单文件删除会检查其他项目是否仍引用该 URL。清空业务数据删除项目、课表、班级、公告及项目引用的媒体，保留配置和预约数据；不递归清理未被引用的历史文件。
- 管理员和学生使用服务端会话；学生身份由会话确定。平票进入 `PENDING_ADMIN`，管理员在排课页面选择最终时间段并填写原因，系统在事务内完成摇号并记录审计。

## 验证

```powershell
cargo test --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
npm run build:frontend
npx playwright install chromium
npm run test:e2e
```

集成测试使用临时数据库，覆盖配置持久化、课表回滚、批量导入、项目生命周期、预约并发/回滚、中文媒体上传和 Range 请求、路径校验、夏令时和原 TypeORM 数据库读取。存在原数据库时通过只读连接生成临时快照验证，不修改业务数据库。

迁移时已完成 4 组大屏查询和 8 项读取接口的新旧逐字段对照。旧源码及依赖已删除，对照脚本随之移除；现有 Rust 集成测试独立运行，不依赖 Node 后端。

## 代码布局

- `backend-rust/src/`：Rust 服务；按配置、项目、班级、课表、预约、统计和文件服务拆分模块。
- `backend-rust/src/schema.sql`：兼容旧表结构的初始化 SQL。
- `backend-rust/tests/api.rs`：HTTP 集成与事务测试。
- `backend/data/`：持久化数据库与上传文件，保留原路径。
- `backend/screen-config.json`：首次启动时导入的大屏配置。
- `admin-frontend/`、`big-screen-frontend/`：保留原前端源码与界面。

`backend/` 仅作为数据和初始配置目录保留，不再包含 Node 后端源码、依赖或启动命令。


## 登录与升级

首次启动创建管理员 `admin`。如果未设置 `ADMIN_PASSWORD`（至少 12 字节，仅首次初始化使用），随机密码写入 `backend/data/admin-bootstrap.txt`（Docker 内 `/data/admin-bootstrap.txt`）。在本机查看该文件，登录管理端后点击“修改密码”；修改后所有该账号会话失效，并移除首次凭据文件。不要提交或公开该文件。通过环境变量初始化时，首次启动后应移除环境变量中的密码。

现有学生账号保留。启动时先生成 `backups/before-auth-*` 完整快照，再把旧明文密码转换为 Argon2id 哈希。原密码仍可登录；迁移快照仍包含旧密码，应限制备份目录访问并在确认迁移和恢复无误后按数据保留要求处理。管理端“账号与审计”可创建学生账号、查看最近 200 条操作记录。旧的测试账号初始化接口已删除。

会话 Cookie 为 HttpOnly / SameSite=Strict，有效期 8 小时，数据库中仅存储随机令牌的 SHA-256 摘要。每个账号 15 分钟内连续失败 5 次后暂时限制登录，密码计算最多并发 4 项；这些限流状态在重启后重置。学生预约及结果查询忽略客户端提交的学号，使用会话身份；管理操作必须为管理员。大屏和公开展示数据无需登录。管理员与学生使用同一个浏览器会话；需要同时操作时使用不同浏览器配置或隐私窗口。

开发默认走 Vite `/api` 代理。`ALLOWED_ORIGINS` 设置允许的跨域前端源（逗号分隔，精确到协议和端口），同源部署不需要添加来源。对外部署使用 HTTPS，并设置 `COOKIE_SECURE=true`；默认 `false` 便于本机 HTTP 使用。若显式设置跨站 `VITE_API_BASE`，应改用同站反向代理以满足 SameSite Cookie 策略。

## 备份与恢复

服务启动后自动执行一次备份，之后每 24 小时备份数据库及上传目录。`BACKUP_INTERVAL_HOURS=0` 关闭定时备份；`BACKUP_KEEP` 默认保留最近 7 个完整 `snapshot-*` 快照，设为 `0` 不自动清理。迁移前快照及其他手工备份不自动清理。备份在写入锁内生成 SQLite `VACUUM INTO` 快照并复制媒体，期间写请求等待，公开读取仍可进行；大量媒体时应将备份安排在低峰期。建议将完整快照再复制到另一块磁盘或独立备份存储。

手工 Docker 备份先停服务，避免另一个进程同时修改媒体：

```powershell
docker compose stop backend
docker compose run --rm backend backup
docker compose up -d
```

恢复只允许写入空目录，不覆盖现有数据。将下面的 `<快照目录名>` 替换为包含 `COMPLETE` 文件的备份目录名：

```powershell
docker compose stop backend
docker compose run --rm backend verify-backup /data/backups/<快照目录名>/app.db
docker compose run --rm backend restore /data/backups/<快照目录名> /data/restored
$env:BACKEND_DATA_DIR = "D:/teaching-screen-main/backend/data/restored"
docker compose up -d
```

恢复会清除会话，所有用户重新登录。备份中的 `screen-config.json` 也会复制到恢复目录，当前配置主要保存在数据库中。只复制一份在线 `app.db` 不能替代上述备份流程。

## 运行检查与接口类型

- `/health`：进程存活；`/ready`：数据库可查询且上传目录可访问。Docker 健康检查使用 `/ready`。
- 请求日志包含响应状态与耗时；业务写入、账号变更和平票裁决另写入 `audit_log`，不记录密码。最新记录见管理端“账号与审计”。
- 数据库使用一个写连接、四个只读连接；多查询读取在同一个 WAL 快照内完成。大屏课表查询按日期范围筛选，预约常用查询新增索引。
- 大屏网络请求有 15 秒超时、GET 有限重试、无取消信号的相同 GET 去重；轮询在上次完成后再调度，失败时退避至 30 秒。每分钟重新获取统计，避免只依赖版本号刷新；离线保留最近数据并显示最后更新时间。
- 登录、身份、密码、创建预约、平票裁决使用 Rust 请求结构和状态枚举。`cargo test --lib` 自动导出 `shared/contracts/` TypeScript 类型；前端直接导入，避免重复定义。其他历史接口暂保留兼容 JSON 契约。
- `/api/openapi.json` 自动生成认证与已类型化预约接口文档；它不是全部历史 API 的目录。
- `.github/workflows/checks.yml` 固定 Rust 1.93.1，拆分后端、前端、浏览器和 Docker 检查。前端构建产物交给浏览器任务复用；浏览器测试使用 3100 端口和临时数据，不会使用业务数据库。
- Docker 测试覆盖重启持久化、停服备份、独立空卷恢复、恢复后媒体逐字节下载及 Range 请求、旧会话失效与重新登录。先执行 `docker build -t teaching-screen-test .`，再执行 `node scripts/docker-smoke.mjs`。
- 实际验证结果及已核实的 Actions 链接见 [2026-12-30 验证记录](docs/verification-2026-12-30.md)。本地验证与远端 CI 结果分别记录。
