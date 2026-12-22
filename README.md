# 教学大屏应用（Rust 后端）

后端已迁移至 Rust / Axum / SQLite，管理端和大屏保留 React。默认入口已切换到 Rust；运行新后端不需要 Node.js。Node.js 仅用于前端开发、构建和可选的新旧实现对照。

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
| 预约 | `/api/reservations`：活动发布、学生登录、测试账号初始化、投票、摇号、抢课、名单、个人结果、结束活动 |
| 大屏聚合 | `/api/render`：KPI、热力图、项目轮播、专业/课程/教师等统计及筛选 |
| 资源 | `/uploads/*`、`/api/user-guide`、`/health` |

还补齐了管理端原本调用、旧后端未实现的 `/api/configs/season`，保存后影响后端返回的节次时间。默认夏令时仍为每年 5 月 1 日至 10 月 7 日。

## 迁移中的行为修正

- 课表整周替换、投票替换、摇号和抢课使用事务，失败时回滚。抢课扣减名额与生成记录同时提交；拒绝重复预约、跨活动投票，重复志愿 ID 去重。
- 日期和课时参数做边界校验；课程不能延伸到第 8 节之后。课表展示使用真实节次时间和上海时区。
- 公告遵循 `visible`，重启不再覆盖自定义公告。大屏读取直接计算最新结果，不保留旧后端的 10 秒缓存。
- 上传采用流式写入，限制与原版一致：图片 5 MiB、PDF 20 MiB、视频 100 MiB。文件名包含项目 ID 和随机后缀，避免同名项目覆盖；旧 URL 继续可读。替换上传保留旧文件以避免破坏历史共享链接，可能留下不再引用的文件。
- 文件访问限定在上传目录内，拒绝目录穿越。单文件删除会检查其他项目是否仍引用该 URL。清空业务数据删除项目、课表、班级、公告及项目引用的媒体，保留配置和预约数据；不递归清理未被引用的历史文件。
- 登录和活动阶段协议沿用原版，没有在本次迁移中引入新的身份令牌/管理员权限系统。第 5、6 名平票仍进入原有 `PENDING_ADMIN` 状态；原项目没有人工裁决接口，本次未扩展该流程。

## 验证

```powershell
cargo test --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
npm run build:frontend
```

集成测试使用临时数据库，覆盖配置持久化、课表回滚、批量导入、项目生命周期、预约并发/回滚、中文媒体上传和 Range 请求、路径校验、夏令时和原 TypeORM 数据库读取。存在原数据库时通过只读连接生成临时快照验证，不修改业务数据库。

保留的旧后端还可用于大屏数据对照：

```powershell
# 仅对照测试需要旧 Node 依赖；正常运行 Rust 不需要。
npm --prefix backend ci
cargo build --locked
npm run test:compat
```

对照脚本创建两份临时数据库，逐字段比较 4 组大屏查询和 8 项项目/课表/配置/预约读取接口，并检查构建后的前端页面与用户指南可通过 HTTP 访问，结束后关闭服务并删除临时快照。运行前先执行 `npm run build:frontend`。

## 代码布局

- `backend-rust/src/`：Rust 服务；按配置、项目、班级、课表、预约、统计和文件服务拆分模块。
- `backend-rust/src/schema.sql`：兼容旧表结构的初始化 SQL。
- `backend-rust/tests/api.rs`：HTTP 集成与事务测试。
- `scripts/compare-render.cjs`：新旧大屏数据对照。
- `backend/src/`：保留原 NestJS 实现供对照/回退，不再是默认启动入口。
- `admin-frontend/`、`big-screen-frontend/`：保留原前端源码与界面。

如果需要回退，停止 Rust 后端后，使用原 `backend/package.json` 中的启动命令，并恢复备份中的 `screen-config.json`；Rust 期间保存的新大屏设置位于 SQLite，旧 FigureController 不会读取这些设置。
