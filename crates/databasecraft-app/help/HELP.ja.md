# DatabaseCraft ヘルプと操作ガイド

Pure Rust 製のリレーショナルデータベース、非第一正規形の **リレーショナルキャンバス** (MIT CSAIL の *SIEUFERD* / Ultorg 風の入れ子パースペクティブ)、そしてクラフト間のデータ統合プラットフォームです (`databasecraft-core`, `databasecraft-store`, `databasecraft-mcp`, `databasecraft-app`)。

## 1. Get Started

1. **デスクトップアプリを起動する**: `cargo run -p databasecraft-app -- --control 14113` を実行します (またはスタートメニューから `databasecraft-app.exe` を起動します)。
2. **現実的なデモデータセットを投入する**: **ドメインコンストラクター** を開き (または `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive` を実行し)、ローカルの `.dbcraft` SQLite データベースに、外部キーで結ばれた複数のテーブルのデータを入れます。
3. **リレーショナルキャンバスを見てみる**: **リレーショナルキャンバス** タブを開くと、親の行と入れ子になった `1:N` の子テーブル (たとえば `customers -> orders -> order_items`) を、直積による行の重複なしに、ひと続きの階層型スプレッドシートで確認できます。
4. **リレーションの展開とインライン集計**: 検出された順方向 (`N:1`) または逆方向 (`1:N`) の外部キーをクリックすると、子パースペクティブや、読みやすいインラインのコンパクト結合を展開できます。親の見出しには `SUM` / `COUNT` / `AVG` のリアルタイム集計を追加できます。
5. **安全に編集し、ほかのクラフトへ渡す**: セルをダブルクリックすると、主キーを使って書き戻します。元に戻す/やり直しは複数段階に対応しています。続いて **クロスクラフト書き出し** を開くと、**DesignCraft**、**DeckCraft**、**WordCraft**、**GridCraft**、**PdfCraft** 向けの検証済み階層ペイロードを出力できます。

## 2. Functions & Architecture

- **リレーショナルキャンバスと SQLite JSON コンパイラー (`databasecraft-core/src/canvas.rs`)**: 入れ子になった視覚的なパースペクティブの AST を、SQLite 3.38 以降の `json_group_array(json_object(...))` クエリに 1 ミリ秒未満でコンパイルします。
- **ローカルファーストの SQLite とベクトルストア (`databasecraft-store`)**: `.dbcraft` は WAL モードの SQLite ストレージです。外部キー制約の適用、FTS5 全文検索、プロセス内のハッシュ化単語ベクトル (`Cosine`, `DotProduct`, `L2`。語彙ベースであり、言語モデルの埋め込みではありません) を備え、Reciprocal Rank Fusion (RRF) で結果を統合します。
- **PostgreSQL と Doltgres (`databasecraft-store/src/pg.rs`)**: ファイル > PostgreSQL / Doltgres に接続 (ホスト、ポート、データベース、ユーザー、伏せ字のパスワード。パスワードは保存されません。「暗号化 (TLS)」は libpq の `sslmode` を設定し、CA ファイルも任意で指定できます)、または `databasecraft-cli <command> --db postgres://user:pass@host:port/db` を使います。テーブル、列、主キー、外部キーは現在のスキーマの `information_schema` から取得します。値はバインドされたテキストパラメーターとして送られ、各列の実際の型にキャストされます。リレーショナルキャンバスは `json_agg(json_build_object(...))` にコンパイルされ、大文字と小文字を区別しないフィルターには `ILIKE` を使います。ステータスには `engine` (`postgres` または `doltgres`)、サーバーのバージョン、`dolt_version` が表示されます。SQLite 専用の機能 (ベクトル、FTS5、プロファイラー、ドクター、サルベージ、インポート、保存済みパースペクティブ) は、サーバーでは「SQLite でのみ利用できます」という旨の応答を返します。
- **自然言語クエリ (`databasecraft-core/src/llm.rs`, `ai.rs`)**: ローカルの Ollama モデルが質問を 1 つの SQLite 文に変換します。SQLite はその文をコンパイルし (実行は決してしません)、読み取り専用かどうかを報告します。設定: `DATABASECRAFT_OLLAMA_URL` (既定値 `http://127.0.0.1:11434`)、`DATABASECRAFT_NLQ_MODEL` (既定値: インストール済みのうち最初に見つかった、コードを扱えるモデル系列。例: `qwen2.5-coder`。埋め込みモデルや `:cloud` モデルは決して選ばれません)、`DATABASECRAFT_NLQ_ENGINE` (`auto`, `llm`, `keyword`)。利用できるモデルがない場合、`auto` はキーワード照合に切り替わり、その理由を表示します。
- **すぐに使えるドメインコンストラクター (`blueprints.rs`, `seed.rs`)**: `small_business`、`billing`、`club`、`surgery`、`creative_agency`、Northwind Traders、EC、映画制作、経営 KPI のスキーマをワンクリックで作成します。
- **CTO 常駐ウォッチドッグとクラフト通知バス (`notifications.rs`)**: ディスク枯渇と、静止テーブル (例: `employees`, `roles`) の異常な更新を検出し、重大度付きの構造化イベント (`info`, `warning`, `critical`, `disaster`) を発行します。
- **共通コマンドバスと MCP (`databasecraft-mcp`)**: CLI、MCP stdio (`MCP 2026-07-28`)、デスクトップ UI の操作は 100%、登録済みの制御ポート `14113` 上で `Command::dispatch` を通して実行されます。

## 3. Usage (GUI, CLI & MCP)

- **GUI (`databasecraft-app`)**:
  - 上部の 8 項目のメニューバー: `File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`
  - `Ctrl+K` - コマンドパレット、`F1` - キーボードショートカット、`F5` - 再読み込み
  - 表示 > サイドバー / ボタンバー / なし でナビゲーションを切り替えます。表示 > インターフェーステーマ でスキンを選びます。表示 > 言語 で英語、ドイツ語、フランス語、スペイン語、日本語、韓国語、中国語を選びます (日本語、韓国語、中国語は、CJK フォントがインストールされている場合のみ)
  - ウィンドウメニューには、すべてのビューが F キーとともに並びます (F2 キャンバス、F3 テーブルデータ、F4 SQL コンソール、F6 RAG、F7 プロファイラー、F8 ドクター、F9 コンストラクター、F10 書き出し、F11 アラート、F12 スキーマ)。`Ctrl+J` でチャットドックの表示を切り替えます
  - テーブルを検索 (サイドバー): 単語を入力すると、そのすべてを含む行を、全テーブルまたは 1 つのテーブルから探します。結果には、各単語が一致した場所が表示されます。「高速検索用にインデックス化」は SQLite のテーブルに検索インデックスを付けます (高速で、関連度順に並び、アクセント記号は無視されます。"muller" で "Müller" が見つかります)。「インデックスを削除」で取り除けます。CLI: `databasecraft-cli text-search "muller wien" --db shop.dbcraft`、`databasecraft-cli text-index --table customers --db shop.dbcraft`
  - 履歴 (サイドバー、Doltgres サーバーのみ): コミットをクリックすると変更されたテーブルが、テーブルをクリックするとその行が表示されます。「この行を変更したのは?」では、各セルを最後に設定した人がわかります。任意の 2 つのコミットやブランチを比較したり、ある日付の時点のテーブル (その日の終わり、サーバーの時計が基準) を表示したりできます。ここやほかの場所で行った変更は、誰かがコミットするまで「未コミット」のままです。コミット... は、確認のうえ、入力したメッセージを付けてそのすべてをコミットします。CLI (読み取り専用、JSON): `databasecraft-cli history log --db postgres://...`、`history diff --from HEAD~1 --to HEAD --table customers`、`history row customers --key id=4`、`history as-of customers 2026-12-23`
  - 多数の変更を一度に、すべて適用するか、まったく適用しないか (CLI と MCP): `databasecraft-cli batch-insert --table people --records @people.json` は、全レコードを挿入するか、1 件も挿入しません。`databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}, ...]'` は、複数の文をまとめて実行し、1 つでも失敗するとすべてロールバックします
  - スキーマビューの「別のデータベースと比較」: ファイルか保存済みの接続を選ぶか、postgres:// URL を入力すると、テーブル、列、外部キー、インデックスの違いを確認できます (「こちら」は開いているデータベース、「相手側」はもう一方のデータベースで、読み取られるだけです)。CLI でも同じことができます: `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`
  - SQL コンソール: 結果の横にある「CSV 書き出し...」(ファイル > 書き出し > クエリ結果を CSV で書き出し からも可能) は、最後の結果の全行を CSV で保存します (BOM 付き UTF-8 なので、Excel でもウムラウトが正しく表示されます。NULL は空のフィールドになります)
  - ファイル > 保存した接続 (接続ビュー): データベースに名前を付けて登録し、ワンクリックで開けます。すべて確認 を使うと、接続できて正常なものがわかります。サーバーの項目にパスワードが保存されることはありません。開くと接続ダイアログに内容が入力され、パスワードの入力を求められます
  - 設定 (編集 > 環境設定) には、スキン、ローカルモデル、キャンバスの密度があります
  - 列の区切り線をドラッグすると幅を変更できます (ダブルクリックでリセット)。見出しをドラッグすると列を並べ替え、使用中のパースペクティブの AST を再コンパイルします。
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
- **MCP (`stdio`)**: `databasecraft-cli mcp` を実行します (`stdout` に純粋な JSON-RPC 2.0 を出力します)。

## 4. Tips & Tricks

- **生の外部キーよりコンパクト結合**: コンパクト結合を有効にすると、意味のわかりにくい数値の `customer_id` 列の代わりに、`customers.company_name` を直接インラインで表示できます。
- **密度の調整**: マトリックスの密度を `Compact`、`Standard`、`Relaxed` から切り替えられます。セカンドモニターに 24 時間 365 日表示する経営ダッシュボードにも使えます。
- **セルの自動書式設定**: 通貨列 (`$1,850.00`)、注文や配送のステータスラベル、等幅数字、等幅フォントのタイムスタンプは、自動的に書式設定されます。
- **まずデモデータで試す**: `databasecraft-cli seed-demo --name ecommerce` (または `northwind`、
  `film`、`executive`) で、試用するためのデータをデータベースに入れられます。
- **元に戻す操作は複数段階**: セルの編集は主キーを使って書き戻され、元に戻す/やり直しで
  1 つずつたどれます。
- **GPU なしでビルドを確認する**: `cargo run -p databasecraft-app -- --smoke`。

## Importing a Microsoft Access Database

ファイル > **Access データベースをインポート...** は、`.mdb` または `.accdb` ファイルを新しいデータベースファイルにコピーして開きます。Access ファイルは読み取られるだけです。パスワードが設定されている場合は、ダイアログに入力してください。パスワードは一度だけ使われ、保存されません。

その後、そのままの形では引き継がれなかったものがレポートに表示されます。レポートは新しいファイルの中に保存されます。ファイル > **Access インポートレポート...** でもう一度開けます。

- **インポートされるもの:** テーブル、主キー、一意インデックスとその他のインデックス、Access が整合性を強制するリレーションシップ (連鎖規則を含む)、単純な既定値。
- **形を変えてインポートされるもの:** 集計列 (数式ではなく値)、複数値フィールド (JSON のリスト)、添付ファイル (ファイルは `<Table>_<Column>` という名前のテーブルに入ります)、SQLite の数値としては長すぎる値を含む通貨型または十進型の列 (テキストとして保持されるため、並べ替えや合計には CAST が必要です)。
- **インポートされないもの:** リンクテーブル (参照先のファイルまたはサーバーはレポートに表示されます。そのファイルもインポートしてください)、入力規則、Access が整合性を強制しないリレーションシップ、フォーム、レポート、マクロ。
- **閲覧とコピーのみ:** 保存済みクエリと VBA コード。ここでは実行されません。

データベースパスワードが設定された古い `.mdb` ファイルは、確認なしで開きます。この形式はデータを暗号化しないためです。

CLI: `databasecraft-cli import-access old.accdb --to new.dbcraft` はレポートを JSON で出力します。パスワードは環境変数 `DATABASECRAFT_ACCESS_PASSWORD` から読み取られます。

## 5. Common Pitfalls & Safety

- **unwrap ゼロの方針**: ワークスペースは `#![deny(clippy::unwrap_used)]` のもとでコンパイルされます。失敗はすべて、型付きの `DatabaseCraftError` を返します。
- **静止テーブルの監査**: 更新頻度の低いテーブル (`employees`, `roles`) を変更すると、CTO ウォッチドッグの監査通知が自動的に発行されます。
- **ヘッドレス CI での検証**: デスクトップ版のビルドは、必ず `cargo run -p databasecraft-app -- --smoke` で GPU なしで検証してください。

## 6. Planned Extensions

- Parquet/CSV に対する **DuckDB による分析** と、要望に応じた **MySQL/Dolt** 対応。
- 語彙ベースのハッシュ化ベクトルに加えて、ローカルの Ollama モデルによる **本物の意味的埋め込み**。
- サーバーのパスワード用の **OS キーチェーン** オプション。
- 書き込み時に確認カードを表示する **チャットのツール呼び出し** (現在のチャットドックは質問に答えるだけで、データを変更することはありません)。

## 7. Other Crafts

- **DesignCraft**: `db_export_merge --target designcraft` によるカタログの見開きページ。
- **DeckCraft**: パースペクティブのクエリから作る役員会向けスライド。
- **WordCraft**: 顧客や注文の行から作る差し込み印刷の契約書。
- **GridCraft**: 平坦なクエリ結果のシート形式での書き出し。
- **PdfCraft**: Datasette 書き出しによる印刷用スナップショット。
- 境界: DatabaseCraft がほかのクラフトのファイルを編集することはありません。ペイロードと JSON を渡し、それを相手のクラフトが描画します。

## 8. Deep Docs & Crate Sub-READMEs

- クレートのドキュメント: [databasecraft-core](crates/databasecraft-core/README.md)、[databasecraft-store](crates/databasecraft-store/README.md)、[databasecraft-mcp](crates/databasecraft-mcp/README.md)、[databasecraft-app](crates/databasecraft-app/README.md)
- アーキテクチャのドキュメント: [CFO リレーショナルキャンバス](docs/CFO_RELATIONAL_CANVAS.md)、[CTO 常駐ウォッチドッグ](docs/CTO_RESIDENT_WATCHDOG.md)、[PRD](docs/PRD.md)、[クラフト間のフロー](docs/CROSS_CRAFT_FLOWS.md)、[RAG 機能](docs/RAG_FACILITY.md)
