# DatabaseCraft 帮助与操作指南

纯 Rust 编写的关系型数据库、非第一范式的 **关系画布** (MIT CSAIL *SIEUFERD* / Ultorg 风格的嵌套视角)，以及跨 Craft 数据合并平台 (`databasecraft-core`, `databasecraft-store`, `databasecraft-mcp`, `databasecraft-app`)。

## 1. Get Started

1. **启动桌面应用**: 运行 `cargo run -p databasecraft-app -- --control 14113` (或从开始菜单启动 `databasecraft-app.exe`)。
2. **填充真实感的演示数据集**: 打开 **领域构建器** (或运行 `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive`)，向本地 `.dbcraft` SQLite 数据库填充由外键关联的多表数据。
3. **探索关系画布**: 打开 **关系画布** 标签页，在一张连续的层级式表格中查看父行及其嵌套的 `1:N` 子表 (例如 `customers -> orders -> order_items`)，不会出现笛卡尔积造成的行重复。
4. **展开关系与内联汇总**: 点击任何已发现的正向 (`N:1`) 或反向 (`1:N`) 外键，即可展开子视角或便于阅读的内联紧凑联接，还可以在父级表头中添加实时的 `SUM` / `COUNT` / `AVG` 汇总。
5. **安全编辑并发布到其他 Craft**: 双击单元格即可按主键写回，并支持多步撤销/重做；然后打开 **跨 Craft 导出**，为 **DesignCraft**、**DeckCraft**、**WordCraft**、**GridCraft** 或 **PdfCraft** 输出经过验证的层级式数据载荷。

## 2. Functions & Architecture

- **关系画布与 SQLite JSON 编译器 (`databasecraft-core/src/canvas.rs`)**: 在不到一毫秒的时间内，将嵌套的可视化视角 AST 编译为 SQLite 3.38+ 的 `json_group_array(json_object(...))` 查询。
- **本地优先的 SQLite 与向量存储 (`databasecraft-store`)**: `.dbcraft` 是 WAL 模式的 SQLite 存储，具有外键约束、FTS5 全文搜索和进程内的哈希词向量 (`Cosine`, `DotProduct`, `L2`；基于词汇，并非语言模型嵌入)，并采用 Reciprocal Rank Fusion (RRF) 融合结果。
- **PostgreSQL 与 Doltgres (`databasecraft-store/src/pg.rs`)**: 使用 文件 > 连接 PostgreSQL / Doltgres (主机、端口、数据库、用户、掩码显示的密码；密码从不保存；“加密 (TLS)”用于设置 libpq 的 `sslmode`，并可选择指定 CA 文件)，或使用 `databasecraft-cli <command> --db postgres://user:pass@host:port/db`。表、列、主键和外键来自当前架构的 `information_schema`。值以绑定的文本参数发送，并转换为各列的实际类型。关系画布会编译为 `json_agg(json_build_object(...))`，并使用 `ILIKE` 进行不区分大小写的筛选。状态会报告 `engine` (`postgres` 或 `doltgres`)、服务器版本和 `dolt_version`。仅限 SQLite 的功能 (向量、FTS5、数据剖析、医生、抢救、导入、已保存的视角) 在服务器上会答复“仅适用于 SQLite”。
- **自然语言查询 (`databasecraft-core/src/llm.rs`, `ai.rs`)**: 本地 Ollama 模型将问题转换为一条 SQLite 语句；SQLite 会编译该语句 (绝不运行)，并报告它是否为只读。设置: `DATABASECRAFT_OLLAMA_URL` (默认为 `http://127.0.0.1:11434`)、`DATABASECRAFT_NLQ_MODEL` (默认: 已安装的第一个具备代码能力的模型系列，例如 `qwen2.5-coder`，绝不会是嵌入模型或 `:cloud` 模型)、`DATABASECRAFT_NLQ_ENGINE` (`auto`, `llm`, `keyword`)。如果没有可用的模型，`auto` 会退回到关键词匹配器，并说明原因。
- **开箱即用的领域构建器 (`blueprints.rs`, `seed.rs`)**: 一键创建 `small_business`、`billing`、`club`、`surgery`、`creative_agency`、Northwind Traders、电商、电影制作和管理层 KPI 的架构。
- **CTO 常驻看门狗与 Craft 通知总线 (`notifications.rs`)**: 检测磁盘不足和静态表 (例如 `employees`, `roles`) 的异常变更，并发布带有严重级别的结构化事件 (`info`, `warning`, `critical`, `disaster`)。
- **通用命令总线与 MCP (`databasecraft-mcp`)**: CLI、MCP stdio (`MCP 2026-07-28`) 和桌面界面的操作 100% 通过已注册控制端口 `14113` 上的 `Command::dispatch` 执行。

## 3. Usage (GUI, CLI & MCP)

- **GUI (`databasecraft-app`)**:
  - 顶部的 8 项菜单栏: `File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`
  - `Ctrl+K` - 命令面板；`F1` - 键盘快捷键；`F5` - 重新加载
  - 视图 > 侧边栏 / 按钮栏 / 无 用于切换导航方式；视图 > 界面主题 用于选择皮肤；视图 > 语言 用于选择英语、德语、法语、西班牙语、日语、韩语或中文 (仅在安装了 CJK 字体时才能选择日语、韩语和中文)
  - 窗口菜单列出所有视图及其 F 键 (F2 画布、F3 表数据、F4 SQL 控制台、F6 RAG、F7 数据剖析、F8 医生、F9 构建器、F10 导出、F11 警报、F12 架构)；`Ctrl+J` 用于显示或隐藏聊天停靠栏
  - 搜索表 (侧边栏): 输入词语，在所有表或某一张表中查找包含全部词语的行。结果会显示每个词语匹配的位置；“建立索引以加快搜索”会为 SQLite 表创建搜索索引 (更快、按相关度排序、忽略重音符号: "muller" 可以找到 "Müller")，“删除索引”则将其移除。CLI: `databasecraft-cli text-search "muller wien" --db shop.dbcraft`、`databasecraft-cli text-index --table customers --db shop.dbcraft`
  - 历史 (侧边栏；仅限 Doltgres 服务器): 点击某次提交可查看它更改了哪些表，点击某张表可查看相应的行，点击“谁更改了这一行？”可查看每个单元格最后由谁设置。可以比较任意两次提交或两个分支，也可以显示某张表在某个日期的样子 (以服务器时钟为准的当天结束时)。在此处或其他地方所做的更改会一直处于“尚未提交”状态，直到有人提交；提交... 会在询问确认后，附上您的说明提交全部更改。CLI (只读，JSON): `databasecraft-cli history log --db postgres://...`、`history diff --from HEAD~1 --to HEAD --table customers`、`history row customers --key id=4`、`history as-of customers 2026-12-23`
  - 一次进行多项更改，要么全部生效，要么全不生效 (CLI 和 MCP): `databasecraft-cli batch-insert --table people --records @people.json` 会插入所有记录，或者一条也不插入；`databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}, ...]'` 会一起运行这些语句，只要有一条失败就全部回滚
  - 架构视图中的“与另一个数据库比较”: 选择文件或已保存的连接，或输入 postgres:// URL，即可查看哪些表、列、外键和索引不同 (“此处”是当前打开的数据库，“对方”是另一个数据库，只会被读取)。CLI 中也可以这样做: `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`
  - SQL 控制台: 结果旁边的“导出 CSV...” (也可使用 文件 > 导出 > 将查询结果导出为 CSV) 会将最近一次结果的所有行保存为 CSV (带 BOM 的 UTF-8，因此 Excel 能正确显示变音字母；NULL 为空字段)
  - 文件 > 已保存的连接 (连接视图): 按名称保存数据库，一键打开；使用 全部检查 可查看哪些数据库可以访问且状态正常。服务器条目从不保存密码；打开条目时会填好连接对话框，并要求输入密码
  - 设置 (编辑 > 偏好设置) 包含皮肤、本地模型和画布密度
  - 拖动列分隔线可调整宽度 (双击可重置)；拖动表头可重新排序，并重新编译当前视角的 AST。
- **CLI (`databasecraft-cli`)**:
  ```powershell
  databasecraft-cli status
  databasecraft-cli watchdog
  databasecraft-cli notifications
  databasecraft-cli seed-demo --name ecommerce
  databasecraft-cli schema-relations --table categories
  databasecraft-cli query --sql "SELECT id, name FROM categories;"
  databasecraft-cli export-merge --query "SELECT sku, title, price, hero_image FROM products;" --target designcraft
  databasecraft-cli skills
  ```
- **MCP (`stdio`)**: 运行 `databasecraft-cli mcp` (在 `stdout` 上输出纯 JSON-RPC 2.0)。

## 4. Tips & Tricks

- **用紧凑联接代替原始外键**: 启用紧凑联接后，会直接内联显示 `customers.company_name`，而不是含义不明的数字 `customer_id` 列。
- **密度控制**: 可在 `Compact`、`Standard` 和 `Relaxed` 矩阵密度之间切换，适合在第二台显示器上全天候显示管理层驾驶舱。
- **智能单元格格式**: 货币列 (`$1,850.00`)、订单/配送状态标签、等宽数字和等宽字体的时间戳都会自动设置格式。
- **先用演示数据试一试**: `databasecraft-cli seed-demo --name ecommerce` (或 `northwind`、
  `film`、`executive`) 会填充一个数据库供您探索。
- **撤销支持多步**: 单元格编辑按主键写回，撤销/重做可以
  逐步回退或恢复这些编辑。
- **无需 GPU 即可检查构建**: `cargo run -p databasecraft-app -- --smoke`。

## Importing a Microsoft Access Database

文件 > **导入 Access 数据库...** 会将 `.mdb` 或 `.accdb` 文件复制到新的数据库文件中并打开它。Access 文件只会被读取。如果文件有密码，请在对话框中输入；密码只使用一次，不会保存。

随后会显示一份报告，列出未能原样导入的内容。报告保存在新文件中: 使用 文件 > **Access 导入报告...** 可再次打开。

- **已导入:** 表、主键、唯一索引和其他索引、Access 强制实施的关系 (包括其级联规则)、简单的默认值。
- **以更改后的形式导入:** 计算列 (导入的是值，而不是公式)、多值字段 (JSON 列表)、附件 (文件存入名为 `<Table>_<Column>` 的表)、含有超出 SQLite 数字长度的值的货币或小数列 (保留为文本，因此对其排序和求和时需要 CAST)。
- **未导入:** 链接表 (报告会说明它们指向哪个文件或服务器；请将该文件也一并导入)、验证规则、Access 未强制实施的关系、窗体、报表和宏。
- **仅供阅读和复制:** 已保存的查询和 VBA 代码。它们不会在这里运行。

带有数据库密码的旧 `.mdb` 文件会直接打开而不询问密码: 该格式并不加密数据。

CLI: `databasecraft-cli import-access old.accdb --to new.dbcraft` 以 JSON 格式输出报告。密码从环境变量 `DATABASECRAFT_ACCESS_PASSWORD` 中读取。

## 5. Common Pitfalls & Safety

- **零 unwrap 策略**: 工作区在 `#![deny(clippy::unwrap_used)]` 下编译；每次失败都会返回类型化的 `DatabaseCraftError`。
- **静态表审计**: 更改很少变动的表 (`employees`, `roles`) 会自动触发 CTO 看门狗的审计通知。
- **无界面 CI 验证**: 请始终通过 `cargo run -p databasecraft-app -- --smoke` 在没有 GPU 的情况下验证桌面版构建。

## 6. Planned Extensions

- 针对 Parquet/CSV 的 **DuckDB 分析**，以及按需提供的 **MySQL/Dolt** 支持。
- 在基于词汇的哈希向量之外，通过本地 Ollama 模型提供 **真正的语义嵌入**。
- 用于保存服务器密码的 **操作系统钥匙串** 选项。
- **聊天工具调用**，写入时显示确认卡片 (目前聊天停靠栏只回答问题，从不更改数据)。

## 7. Other Crafts

- **DesignCraft**: 由 `db_export_merge --target designcraft` 生成的目录跨页。
- **DeckCraft**: 由视角查询生成的董事会幻灯片。
- **WordCraft**: 由客户/订单行生成的邮件合并合同。
- **GridCraft**: 将扁平查询结果导出为工作表形式。
- **PdfCraft**: 通过 Datasette 导出生成的可印刷快照。
- 边界: DatabaseCraft 从不编辑其他 Craft 的文件；它只交出数据载荷和 JSON，由对方 Craft 渲染。

## 8. Deep Docs & Crate Sub-READMEs

- Crate 文档: [databasecraft-core](crates/databasecraft-core/README.md)、[databasecraft-store](crates/databasecraft-store/README.md)、[databasecraft-mcp](crates/databasecraft-mcp/README.md)、[databasecraft-app](crates/databasecraft-app/README.md)
- 架构文档: [CFO 关系画布](docs/CFO_RELATIONAL_CANVAS.md)、[CTO 常驻看门狗](docs/CTO_RESIDENT_WATCHDOG.md)、[PRD](docs/PRD.md)、[跨 Craft 流程](docs/CROSS_CRAFT_FLOWS.md)、[RAG 功能](docs/RAG_FACILITY.md)
