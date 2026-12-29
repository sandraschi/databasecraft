# DatabaseCraft 도움말 및 사용 안내서

순수 Rust로 만든 관계형 데이터베이스, 비제1정규형 **관계형 캔버스** (MIT CSAIL *SIEUFERD* / Ultorg 방식의 중첩 관점), 그리고 크래프트 간 데이터 병합 플랫폼입니다 (`databasecraft-core`, `databasecraft-store`, `databasecraft-mcp`, `databasecraft-app`).

## 1. Get Started

1. **데스크톱 앱 실행**: `cargo run -p databasecraft-app -- --control 14113` 명령을 실행합니다 (또는 시작 메뉴에서 `databasecraft-app.exe` 파일을 실행합니다).
2. **현실적인 데모 데이터 채우기**: **도메인 생성기** 를 열어 (또는 `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive` 명령을 실행하여) 로컬 `.dbcraft` SQLite 데이터베이스에 외래 키로 연결된 여러 테이블의 데이터를 채웁니다.
3. **관계형 캔버스 살펴보기**: **관계형 캔버스** 탭을 열면 부모 행과 중첩된 `1:N` 자식 테이블(예: `customers -> orders -> order_items`)을 카테시안 곱에 의한 행 중복 없이 하나로 이어진 계층형 스프레드시트에서 볼 수 있습니다.
4. **관계 펼치기와 인라인 집계**: 발견된 정방향(`N:1`) 또는 역방향(`1:N`) 외래 키를 클릭하면 자식 관점이나 읽기 쉬운 인라인 간결 조인을 펼칠 수 있고, 부모 머리글에 실시간 `SUM` / `COUNT` / `AVG` 집계를 추가할 수 있습니다.
5. **안전하게 편집하고 다른 크래프트로 내보내기**: 셀을 두 번 클릭하면 기본 키를 기준으로 값을 다시 기록하며, 여러 단계의 실행 취소/다시 실행을 지원합니다. 그런 다음 **크래프트 간 내보내기** 를 열어 **DesignCraft**, **DeckCraft**, **WordCraft**, **GridCraft** 또는 **PdfCraft** 용으로 검증된 계층형 페이로드를 내보냅니다.

## 2. Functions & Architecture

- **관계형 캔버스와 SQLite JSON 컴파일러 (`databasecraft-core/src/canvas.rs`)**: 중첩된 시각적 관점 AST를 SQLite 3.38 이상의 `json_group_array(json_object(...))` 쿼리로 1밀리초 안에 컴파일합니다.
- **로컬 우선 SQLite 및 벡터 저장소 (`databasecraft-store`)**: `.dbcraft` 파일은 WAL 모드의 SQLite 저장소입니다. 외래 키 제약 적용, FTS5 전문 검색, 프로세스 내 해시 단어 벡터(`Cosine`, `DotProduct`, `L2`; 어휘 기반이며 언어 모델 임베딩이 아님)를 제공하고 Reciprocal Rank Fusion (RRF)으로 결과를 결합합니다.
- **PostgreSQL 및 Doltgres (`databasecraft-store/src/pg.rs`)**: 파일 > PostgreSQL / Doltgres에 연결 (호스트, 포트, 데이터베이스, 사용자, 가려진 비밀번호; 비밀번호는 저장되지 않음; "암호화 (TLS)"는 libpq의 `sslmode` 값을 설정하며 CA 파일을 선택적으로 지정할 수 있음) 또는 `databasecraft-cli <command> --db postgres://user:pass@host:port/db` 명령을 사용합니다. 테이블, 열, 기본 키, 외래 키는 현재 스키마의 `information_schema` 에서 가져옵니다. 값은 바인딩된 텍스트 매개변수로 전송되어 각 열의 실제 형식으로 변환됩니다. 관계형 캔버스는 `json_agg(json_build_object(...))` 로 컴파일되며, 대소문자를 구분하지 않는 필터에는 `ILIKE` 를 사용합니다. 상태에는 `engine` (`postgres` 또는 `doltgres`), 서버 버전, `dolt_version` 이 표시됩니다. SQLite 전용 기능(벡터, FTS5, 프로파일러, 닥터, 구제, 가져오기, 저장된 관점)은 서버에서 "SQLite에서만 사용할 수 있음"이라는 뜻의 응답을 냅니다.
- **자연어 쿼리 (`databasecraft-core/src/llm.rs`, `ai.rs`)**: 로컬 Ollama 모델이 질문을 하나의 SQLite 문으로 바꿉니다. SQLite는 이 문을 컴파일하고(절대 실행하지 않음) 읽기 전용인지 알려 줍니다. 설정: `DATABASECRAFT_OLLAMA_URL` (기본값 `http://127.0.0.1:11434`), `DATABASECRAFT_NLQ_MODEL` (기본값: 설치된 모델 중 처음으로 발견된 코드 지원 모델 계열, 예: `qwen2.5-coder`; 임베딩 모델이나 `:cloud` 모델은 절대 선택하지 않음), `DATABASECRAFT_NLQ_ENGINE` (`auto`, `llm`, `keyword`). 사용할 수 있는 모델이 없으면 `auto` 는 키워드 매칭으로 전환하고 그 이유를 알려 줍니다.
- **바로 쓰는 도메인 생성기 (`blueprints.rs`, `seed.rs`)**: `small_business`, `billing`, `club`, `surgery`, `creative_agency`, Northwind Traders, 전자상거래, 영화 제작, 경영 KPI용 스키마를 클릭 한 번으로 만듭니다.
- **CTO 상주 감시와 크래프트 알림 버스 (`notifications.rs`)**: 디스크 부족과 정지된 테이블(예: `employees`, `roles`)의 비정상적인 변경을 감지하고, 심각도가 지정된 구조화된 이벤트(`info`, `warning`, `critical`, `disaster`)를 발행합니다.
- **공용 명령 버스와 MCP (`databasecraft-mcp`)**: CLI, MCP stdio(`MCP 2026-07-28`), 데스크톱 UI의 모든 동작은 100% 등록된 제어 포트 `14113` 에서 `Command::dispatch` 를 통해 실행됩니다.

## 3. Usage (GUI, CLI & MCP)

- **GUI (`databasecraft-app`)**:
  - 상단의 8개 메뉴 막대: `File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`
  - `Ctrl+K` - 명령 팔레트; `F1` - 키보드 단축키; `F5` - 다시 로드
  - 보기 > 사이드바 / 버튼 바 / 없음 에서 탐색 방식을 바꿉니다. 보기 > 인터페이스 테마 에서 스킨을 고릅니다. 보기 > 언어 에서 영어, 독일어, 프랑스어, 스페인어, 일본어, 한국어 또는 중국어를 고릅니다 (일본어, 한국어, 중국어는 CJK 글꼴이 설치된 경우에만 가능)
  - 창 메뉴에는 모든 보기가 F 키와 함께 나열됩니다 (F2 캔버스, F3 테이블 데이터, F4 SQL 콘솔, F6 RAG, F7 프로파일러, F8 닥터, F9 생성기, F10 내보내기, F11 경고, F12 스키마). `Ctrl+J` 키로 채팅 도크를 켜고 끕니다
  - 테이블 검색 (사이드바): 단어를 입력하면 그 단어를 모두 포함하는 행을 모든 테이블 또는 한 테이블에서 찾습니다. 결과에는 각 단어가 일치한 위치가 표시됩니다. "빠른 검색용 색인 만들기"는 SQLite 테이블에 검색 색인을 만듭니다 (더 빠르고, 관련도순으로 정렬되며, 악센트를 무시함: "muller"로 "Müller"를 찾음). "색인 제거"는 이 색인을 없앱니다. CLI: `databasecraft-cli text-search "muller wien" --db shop.dbcraft`, `databasecraft-cli text-index --table customers --db shop.dbcraft`
  - 기록 (사이드바; Doltgres 서버 전용): 커밋을 클릭하면 변경된 테이블을, 테이블을 클릭하면 해당 행을 볼 수 있습니다. "이 행을 누가 바꿨나요?"에서는 각 셀을 마지막으로 설정한 사람을 확인할 수 있습니다. 두 커밋이나 브랜치를 골라 비교하거나, 특정 날짜의 테이블 모습(서버 시계 기준으로 그날이 끝나는 시점)을 볼 수 있습니다. 여기나 다른 곳에서 변경한 내용은 누군가 커밋할 때까지 "아직 커밋되지 않음" 상태로 남습니다. 커밋... 은 확인을 거친 뒤, 입력한 메시지와 함께 이 변경 내용을 모두 커밋합니다. CLI (읽기 전용, JSON): `databasecraft-cli history log --db postgres://...`, `history diff --from HEAD~1 --to HEAD --table customers`, `history row customers --key id=4`, `history as-of customers 2026-12-23`
  - 여러 변경을 한 번에, 전부 적용하거나 전혀 적용하지 않기 (CLI 및 MCP): `databasecraft-cli batch-insert --table people --records @people.json` 명령은 모든 레코드를 삽입하거나 하나도 삽입하지 않습니다. `databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}, ...]'` 명령은 여러 문을 함께 실행하고, 하나라도 실패하면 모두 롤백합니다
  - 스키마 보기의 "다른 데이터베이스와 비교": 파일이나 저장된 연결을 고르거나 postgres:// URL을 입력하면 어떤 테이블, 열, 외래 키, 색인이 다른지 볼 수 있습니다 ("여기"는 열려 있는 데이터베이스, "저쪽"은 다른 데이터베이스이며 읽기만 함). CLI에서도 같은 작업을 할 수 있습니다: `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`
  - SQL 콘솔: 결과 옆의 "CSV 내보내기..." (파일 > 내보내기 > 쿼리 결과를 CSV로 내보내기 에서도 가능)는 마지막 결과의 모든 행을 CSV로 저장합니다 (BOM이 있는 UTF-8이므로 Excel에서 움라우트가 올바르게 표시되며, NULL은 빈 필드가 됨)
  - 파일 > 저장된 연결 (연결 보기): 데이터베이스를 이름으로 보관하고 클릭 한 번으로 엽니다. 모두 확인 을 누르면 어떤 데이터베이스에 접속할 수 있고 정상인지 볼 수 있습니다. 서버 항목에는 비밀번호가 절대 저장되지 않습니다. 항목을 열면 연결 대화 상자가 채워지고 비밀번호를 묻습니다
  - 설정 (편집 > 환경설정)에는 스킨, 로컬 모델, 캔버스 밀도가 있습니다
  - 열 구분선을 끌어 너비를 조절합니다 (두 번 클릭하면 초기화). 머리글을 끌면 열 순서가 바뀌고 현재 관점의 AST가 다시 컴파일됩니다.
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
- **MCP (`stdio`)**: `databasecraft-cli mcp` 명령을 실행합니다 (`stdout` 에 순수한 JSON-RPC 2.0을 출력합니다).

## 4. Tips & Tricks

- **원시 외래 키 대신 간결 조인**: 간결 조인을 켜면 의미를 알기 어려운 숫자 `customer_id` 열 대신 `customers.company_name` 값을 바로 인라인으로 표시합니다.
- **밀도 조절**: 매트릭스 밀도를 `Compact`, `Standard`, `Relaxed` 중에서 바꿀 수 있어, 보조 모니터에 24시간 내내 띄워 두는 경영진용 현황판으로도 쓸 수 있습니다.
- **똑똑한 셀 서식**: 통화 열(`$1,850.00`), 주문/배송 상태 라벨, 고정 폭 숫자, 고정 폭 글꼴의 타임스탬프에 서식이 자동으로 적용됩니다.
- **먼저 데모 데이터로 시험하기**: `databasecraft-cli seed-demo --name ecommerce` (또는 `northwind`,
  `film`, `executive`) 명령은 살펴볼 수 있도록 데이터베이스를 채웁니다.
- **실행 취소는 여러 단계**: 셀 편집은 기본 키를 기준으로 다시 기록되며, 실행 취소/다시 실행으로
  하나씩 되짚어 갈 수 있습니다.
- **GPU 없이 빌드 확인하기**: `cargo run -p databasecraft-app -- --smoke`.

## Importing a Microsoft Access Database

파일 > **Access 데이터베이스 가져오기...** 는 `.mdb` 또는 `.accdb` 파일을 새 데이터베이스 파일로 복사하고 엽니다. Access 파일은 읽기만 합니다. 파일에 비밀번호가 있으면 대화 상자에 입력하십시오. 비밀번호는 한 번만 사용되며 저장되지 않습니다.

그런 다음 그대로 옮겨지지 않은 항목이 보고서에 표시됩니다. 보고서는 새 파일 안에 저장되며, 파일 > **Access 가져오기 보고서...** 로 다시 열 수 있습니다.

- **가져옴:** 테이블, 기본 키, 고유 색인과 기타 색인, Access가 무결성을 강제하는 관계(연쇄 규칙 포함), 단순한 기본값.
- **변경된 형태로 가져옴:** 계산 열(수식이 아닌 값), 다중 값 필드(JSON 목록), 첨부 파일(파일은 `<Table>_<Column>` 이라는 이름의 테이블에 들어감), SQLite 숫자로 담기에 너무 긴 값이 있는 통화 또는 10진수 열(텍스트로 보관되므로 정렬과 합계에 CAST가 필요함).
- **가져오지 않음:** 연결된 테이블(어떤 파일이나 서버를 가리키는지 보고서에 표시됨; 해당 파일도 가져오십시오), 유효성 검사 규칙, Access가 무결성을 강제하지 않는 관계, 폼, 보고서, 매크로.
- **읽기와 복사만 가능:** 저장된 쿼리와 VBA 코드. 여기서는 실행되지 않습니다.

데이터베이스 비밀번호가 있는 오래된 `.mdb` 파일은 묻지 않고 열립니다. 이 형식은 데이터를 암호화하지 않기 때문입니다.

CLI: `databasecraft-cli import-access old.accdb --to new.dbcraft` 명령은 보고서를 JSON으로 출력합니다. 비밀번호는 환경 변수 `DATABASECRAFT_ACCESS_PASSWORD` 에서 읽습니다.

## 5. Common Pitfalls & Safety

- **unwrap 금지 정책**: 작업 영역은 `#![deny(clippy::unwrap_used)]` 설정으로 컴파일됩니다. 모든 실패는 형식이 지정된 `DatabaseCraftError` 를 반환합니다.
- **정지된 테이블 감사**: 변경이 드문 테이블(`employees`, `roles`)을 변경하면 CTO 감시의 감사 알림이 자동으로 발생합니다.
- **헤드리스 CI 검증**: 데스크톱 빌드는 항상 `cargo run -p databasecraft-app -- --smoke` 명령으로 GPU 없이 검증하십시오.

## 6. Planned Extensions

- Parquet/CSV에 대한 **DuckDB 분석** 과 요청에 따른 **MySQL/Dolt** 지원.
- 어휘 기반 해시 벡터와 함께 쓰는, 로컬 Ollama 모델을 통한 **진정한 의미 임베딩**.
- 서버 비밀번호를 위한 **OS 키체인** 옵션.
- 쓰기 작업에 확인 카드를 표시하는 **채팅 도구 호출** (현재 채팅 도크는 질문에 답할 뿐이며 데이터를 절대 변경하지 않습니다).

## 7. Other Crafts

- **DesignCraft**: `db_export_merge --target designcraft` 로 만드는 카탈로그 펼침면.
- **DeckCraft**: 관점 쿼리로 만드는 이사회용 슬라이드.
- **WordCraft**: 고객/주문 행으로 만드는 메일 머지 계약서.
- **GridCraft**: 평면 쿼리 결과를 시트 형태로 내보내기.
- **PdfCraft**: Datasette 내보내기를 통한 인쇄용 스냅샷.
- 경계: DatabaseCraft는 다른 크래프트의 파일을 절대 편집하지 않습니다. 페이로드와 JSON을 넘겨주면 상대 크래프트가 이를 렌더링합니다.

## 8. Deep Docs & Crate Sub-READMEs

- 크레이트 문서: [databasecraft-core](crates/databasecraft-core/README.md), [databasecraft-store](crates/databasecraft-store/README.md), [databasecraft-mcp](crates/databasecraft-mcp/README.md), [databasecraft-app](crates/databasecraft-app/README.md)
- 아키텍처 문서: [CFO 관계형 캔버스](docs/CFO_RELATIONAL_CANVAS.md), [CTO 상주 감시](docs/CTO_RESIDENT_WATCHDOG.md), [PRD](docs/PRD.md), [크래프트 간 흐름](docs/CROSS_CRAFT_FLOWS.md), [RAG 기능](docs/RAG_FACILITY.md)
