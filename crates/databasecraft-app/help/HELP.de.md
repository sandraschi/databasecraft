# DatabaseCraft: Hilfe & Bedienungsanleitung

Relationale Datenbank in reinem Rust, **Relationaler Canvas** ohne erste Normalform (verschachtelte Perspektiven im Stil von MIT CSAIL *SIEUFERD* / Ultorg) und Plattform zum Zusammenführen von Daten zwischen den Crafts (`databasecraft-core`, `databasecraft-store`, `databasecraft-mcp`, `databasecraft-app`).

## 1. Get Started

1. **Desktop-App starten**: Führen Sie `cargo run -p databasecraft-app -- --control 14113` aus (oder starten Sie `databasecraft-app.exe` über das Startmenü).
2. **Einen realistischen Demo-Datensatz anlegen**: Öffnen Sie den **Domänen-Baukasten** (oder führen Sie `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive` aus), um eine lokale `.dbcraft`-SQLite-Datenbank mit Fremdschlüsseln über mehrere Tabellen zu füllen.
3. **Den Relationalen Canvas erkunden**: Öffnen Sie den Tab **Relationaler Canvas**, um übergeordnete Zeilen mit verschachtelten `1:N`-Untertabellen (zum Beispiel `customers -> orders -> order_items`) in einer durchgehenden hierarchischen Tabelle zu betrachten, ohne kartesische Zeilenduplikate.
4. **Beziehungen verzweigen & Zusammenfassungen einbetten**: Klicken Sie auf einen beliebigen erkannten Fremdschlüssel, vorwärts (`N:1`) oder rückwärts (`1:N`), um untergeordnete Perspektiven zu verzweigen oder gut lesbare kompakte Joins einzubetten, und fügen Sie in den übergeordneten Kopfzeilen `SUM`- / `COUNT`- / `AVG`-Zusammenfassungen in Echtzeit hinzu.
5. **Sicher bearbeiten & an andere Crafts übergeben**: Doppelklicken Sie auf Zellen, um sie über den Primärschlüssel zurückzuschreiben, mit mehrstufigem Rückgängigmachen und Wiederholen. Öffnen Sie dann **Export an andere Crafts**, um geprüfte hierarchische Nutzdaten für **DesignCraft**, **DeckCraft**, **WordCraft**, **GridCraft** oder **PdfCraft** auszugeben.

## 2. Functions & Architecture

- **Relationaler Canvas & SQLite-JSON-Compiler (`databasecraft-core/src/canvas.rs`)**: Übersetzt die ASTs verschachtelter visueller Perspektiven in weniger als einer Millisekunde in `json_group_array(json_object(...))`-Abfragen für SQLite 3.38+.
- **Lokaler SQLite- & Vektorspeicher (`databasecraft-store`)**: `.dbcraft`-SQLite-Speicher im WAL-Modus mit erzwungenen Fremdschlüsseln, FTS5-Volltextsuche und gehashten Wortvektoren im selben Prozess (`Cosine`, `DotProduct`, `L2`; lexikalisch, kein Embedding eines Sprachmodells) mit Reciprocal Rank Fusion (RRF).
- **PostgreSQL & Doltgres (`databasecraft-store/src/pg.rs`)**: Datei > Mit PostgreSQL / Doltgres verbinden (Host, Port, Datenbank, Benutzer, verdecktes Passwort; wird nie gespeichert; "Verschlüsselung (TLS)" setzt `sslmode` von libpq, optional mit einer CA-Datei) oder `databasecraft-cli <command> --db postgres://user:pass@host:port/db`. Tabellen, Spalten, Primär- und Fremdschlüssel stammen aus `information_schema` des aktuellen Schemas. Werte werden als gebundene Textparameter gesendet und in den tatsächlichen Typ der jeweiligen Spalte umgewandelt. Der Relationale Canvas wird in `json_agg(json_build_object(...))` übersetzt und verwendet `ILIKE` für Filter ohne Unterscheidung von Groß- und Kleinschreibung. Der Status meldet `engine` (`postgres` oder `doltgres`), die Serverversion und `dolt_version`. Funktionen, die es nur für SQLite gibt (Vektoren, FTS5, Datenprofil, Doktor, Datenrettung, Importe, gespeicherte Perspektiven), antworten auf einem Server mit "only available for SQLite".
- **Abfragen in natürlicher Sprache (`databasecraft-core/src/llm.rs`, `ai.rs`)**: Ein lokales Ollama-Modell macht aus einer Frage eine einzelne SQLite-Anweisung; SQLite kompiliert sie (führt sie nie aus) und meldet, ob sie nur liest. Einstellungen: `DATABASECRAFT_OLLAMA_URL` (Standard: `http://127.0.0.1:11434`), `DATABASECRAFT_NLQ_MODEL` (Standard: die erste installierte Modellfamilie, die Code beherrscht, z. B. `qwen2.5-coder`, nie ein Embedding- oder `:cloud`-Modell), `DATABASECRAFT_NLQ_ENGINE` (`auto`, `llm`, `keyword`). Ist kein Modell erreichbar, weicht `auto` auf den Stichwort-Abgleich aus und nennt den Grund.
- **Schlüsselfertiger Domänen-Baukasten (`blueprints.rs`, `seed.rs`)**: Schemas mit einem Klick für `small_business`, `billing`, `club`, `surgery`, `creative_agency`, Northwind Traders, E-Commerce, Filmproduktion und Management-Kennzahlen.
- **Residenter CTO-Watchdog & Craft-Benachrichtigungsbus (`notifications.rs`)**: Erkennt knappen Speicherplatz und auffällige Änderungen an sonst ruhigen Tabellen (z. B. `employees`, `roles`) und veröffentlicht strukturierte Ereignisse mit Schweregrad (`info`, `warning`, `critical`, `disaster`).
- **Universeller Befehlsbus & MCP (`databasecraft-mcp`)**: 100 % der Aktionen aus CLI, MCP stdio (`MCP 2026-07-28`) und Desktop-Oberfläche laufen über `Command::dispatch` auf dem registrierten Steuerport `14113`.

## 3. Usage (GUI, CLI & MCP)

- **GUI (`databasecraft-app`)**:
  - Obere Menüleiste mit 8 Menüs: `File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`
  - `Ctrl+K` - Befehlspalette; `F1` - Tastenkürzel; `F5` - Neu laden
  - Ansicht > Seitenleiste / Schaltflächenleiste / Keine schaltet die Navigation um; Ansicht > Oberflächendesign wählt einen Skin; Ansicht > Sprache wählt Englisch, Deutsch, Französisch, Spanisch, Japanisch, Koreanisch oder Chinesisch (CJK nur, wenn eine CJK-Schriftart installiert ist)
  - Das Menü Fenster listet jede Ansicht mit ihrer F-Taste auf (F2 Canvas, F3 Tabellendaten, F4 SQL-Konsole, F6 RAG, F7 Datenprofil, F8 Doktor, F9 Baukasten, F10 Export, F11 Alarme, F12 Schema); `Ctrl+J` blendet den Chatbereich ein oder aus
  - Tabellen durchsuchen (Seitenleiste): Geben Sie Wörter ein, um die Zeilen zu finden, die alle davon enthalten, in jeder Tabelle oder in einer einzelnen. Die Ergebnisse zeigen, wo jedes Wort gefunden wurde; "Für schnellere Suche indizieren" gibt einer SQLite-Tabelle einen Suchindex (schneller, nach Relevanz sortiert, Akzente werden ignoriert: "muller" findet "Müller"), "Index entfernen" nimmt ihn wieder weg. CLI: `databasecraft-cli text-search "muller wien" --db shop.dbcraft`, `databasecraft-cli text-index --table customers --db shop.dbcraft`
  - Verlauf (Seitenleiste; nur Doltgres-Server): Klicken Sie auf einen Commit, um zu sehen, welche Tabellen er geändert hat, auf eine Tabelle, um die Zeilen zu sehen, und auf "Wer hat diese Zeile geändert?", um zu sehen, wer jede Zelle zuletzt gesetzt hat. Vergleichen Sie zwei beliebige Commits oder Branches, oder zeigen Sie eine Tabelle so an, wie sie an einem Datum war (am Ende dieses Tages, nach der Uhr des Servers). Änderungen, die hier oder anderswo gemacht wurden, bleiben "noch nicht committet", bis jemand sie committet; Commit... übernimmt nach einer Rückfrage alle davon, mit Ihrer Nachricht. CLI (nur lesend, JSON): `databasecraft-cli history log --db postgres://...`, `history diff --from HEAD~1 --to HEAD --table customers`, `history row customers --key id=4`, `history as-of customers 2026-12-23`
  - Viele Änderungen auf einmal, alle oder keine (CLI und MCP): `databasecraft-cli batch-insert --table people --records @people.json` fügt jeden Datensatz ein oder keinen; `databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}, ...]'` führt die Anweisungen zusammen aus und macht alle rückgängig, wenn eine fehlschlägt
  - Schema-Ansicht, "Mit einer anderen Datenbank vergleichen": Wählen Sie eine Datei oder eine gespeicherte Verbindung, oder geben Sie eine postgres://-URL ein, um zu sehen, welche Tabellen, Spalten, Fremdschlüssel und Indizes sich unterscheiden ("hier" ist die geöffnete Datenbank, "dort" die andere, die nur gelesen wird). Dasselbe über die CLI: `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`
  - SQL-Konsole: "CSV exportieren..." neben einem Ergebnis (auch Datei > Export > Abfrageergebnis als CSV exportieren) speichert jede Zeile des letzten Ergebnisses als CSV (UTF-8 mit BOM, damit Excel Umlaute anzeigt; NULL ist ein leeres Feld)
  - Datei > Gespeicherte Verbindungen (die Ansicht Verbindungen): Bewahren Sie Datenbanken unter einem Namen auf und öffnen Sie eine mit einem Klick; Alle prüfen zeigt, welche erreichbar und in Ordnung sind. Servereinträge speichern nie das Passwort; beim Öffnen wird der Dialog Verbinden ausgefüllt und danach gefragt
  - Einstellungen (Bearbeiten > Einstellungen) enthält den Skin, das lokale Modell und die Dichte des Canvas
  - Ziehen Sie die Spaltentrenner, um die Breite zu ändern (Doppelklick setzt sie zurück); ziehen Sie Spaltenköpfe, um die Reihenfolge zu ändern und den AST der aktiven Perspektive neu zu kompilieren.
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
- **MCP (`stdio`)**: Führen Sie `databasecraft-cli mcp` aus (reines JSON-RPC 2.0 auf `stdout`).

## 4. Tips & Tricks

- **Kompakte Joins statt roher Fremdschlüssel**: Aktivieren Sie kompakte Joins, um `customers.company_name` direkt eingebettet anzuzeigen statt nichtssagender numerischer `customer_id`-Spalten.
- **Dichte einstellen**: Wechseln Sie zwischen den Dichtestufen `Compact`, `Standard` und `Relaxed`, etwa für ein Management-Cockpit, das rund um die Uhr auf dem zweiten Monitor läuft.
- **Intelligente Zellformatierung**: Währungsspalten (`$1,850.00`), Statusmarken für Bestellungen und Lieferungen, Tabellenziffern und Zeitstempel in Festbreitenschrift werden automatisch formatiert.
- **Zuerst mit Demodaten ausprobieren**: `databasecraft-cli seed-demo --name ecommerce` (oder `northwind`,
  `film`, `executive`) füllt eine Datenbank zum Erkunden.
- **Rückgängig geht in mehreren Schritten**: Zelländerungen werden über den Primärschlüssel zurückgeschrieben, und
  Rückgängig/Wiederholen geht sie einzeln durch.
- **Builds ohne GPU prüfen**: `cargo run -p databasecraft-app -- --smoke`.

## Importing a Microsoft Access Database

Datei > **Access-Datenbank importieren...** kopiert eine `.mdb`- oder `.accdb`-Datei in eine neue Datenbankdatei und öffnet diese. Die Access-Datei wird nur gelesen. Hat sie ein Passwort, geben Sie es im Dialog ein; es wird einmal verwendet und nicht gespeichert.

Danach zeigt ein Bericht, was nicht exakt übernommen wurde. Er wird in der neuen Datei gespeichert: Datei > **Access-Importbericht...** öffnet ihn wieder.

- **Importiert:** Tabellen, Primärschlüssel, eindeutige und andere Indizes, Beziehungen, die Access erzwingt (mit ihren Kaskadenregeln), einfache Standardwerte.
- **In veränderter Form importiert:** berechnete Spalten (die Werte, nicht die Formel), mehrwertige Felder (eine JSON-Liste), Anlagen (die Dateien kommen in eine Tabelle namens `<Table>_<Column>`), Währungs- oder Dezimalspalten mit einem Wert, der für eine SQLite-Zahl zu lang ist (als Text behalten, daher brauchen Sortierung und Summen darauf ein CAST).
- **Nicht importiert:** verknüpfte Tabellen (der Bericht nennt die Datei oder den Server, auf den sie verweisen; importieren Sie diese Datei ebenfalls), Gültigkeitsregeln, Beziehungen, die Access nicht erzwingt, Formulare, Berichte und Makros.
- **Nur zum Lesen und Kopieren:** gespeicherte Abfragen und VBA-Code. Sie laufen hier nicht.

Alte `.mdb`-Dateien mit einem Datenbankpasswort öffnen sich ohne Rückfrage: Dieses Format verschlüsselt die Daten nicht.

CLI: `databasecraft-cli import-access old.accdb --to new.dbcraft` gibt den Bericht als JSON aus. Ein Passwort wird aus der Umgebungsvariablen `DATABASECRAFT_ACCESS_PASSWORD` gelesen.

## 5. Common Pitfalls & Safety

- **Kein Unwrap**: Der Workspace wird unter `#![deny(clippy::unwrap_used)]` kompiliert; jeder Fehler liefert einen typisierten `DatabaseCraftError`.
- **Überwachung ruhiger Tabellen**: Änderungen an Tabellen, die sich selten ändern (`employees`, `roles`), lösen automatisch Prüfbenachrichtigungen des CTO-Watchdogs aus.
- **CI-Prüfung ohne Bildschirm**: Prüfen Sie Desktop-Builds ohne GPU immer mit `cargo run -p databasecraft-app -- --smoke`.

## 6. Planned Extensions

- **DuckDB-Analysen** über Parquet/CSV und **MySQL/Dolt** bei Bedarf.
- **Echte semantische Embeddings** über ein lokales Ollama-Modell neben den lexikalischen gehashten Vektoren.
- Eine Option für den **Schlüsselbund des Betriebssystems** für Serverpasswörter.
- **Werkzeugaufrufe im Chat** mit Bestätigungskarten für Schreibzugriffe (der Chatbereich beantwortet heute Fragen und ändert nie Daten).

## 7. Other Crafts

- **DesignCraft**: Katalogseiten aus `db_export_merge --target designcraft`.
- **DeckCraft**: Vorstandsfolien aus Perspektivenabfragen.
- **WordCraft**: Serienbrief-Verträge aus Kunden- und Bestellzeilen.
- **GridCraft**: Exporte flacher Abfrageergebnisse in Tabellenblattform.
- **PdfCraft**: druckfertige Momentaufnahmen über Datasette-Exporte.
- Grenzen: DatabaseCraft bearbeitet nie die Dateien eines anderen Crafts; es übergibt Nutzdaten und JSON, die der andere Craft darstellt.

## 8. Deep Docs & Crate Sub-READMEs

- Crate-Dokumentation: [databasecraft-core](crates/databasecraft-core/README.md), [databasecraft-store](crates/databasecraft-store/README.md), [databasecraft-mcp](crates/databasecraft-mcp/README.md), [databasecraft-app](crates/databasecraft-app/README.md)
- Architektur-Dokumentation: [Relationaler Canvas für CFOs](docs/CFO_RELATIONAL_CANVAS.md), [Residenter CTO-Watchdog](docs/CTO_RESIDENT_WATCHDOG.md), [PRD](docs/PRD.md), [Abläufe zwischen den Crafts](docs/CROSS_CRAFT_FLOWS.md), [RAG-Funktion](docs/RAG_FACILITY.md)
