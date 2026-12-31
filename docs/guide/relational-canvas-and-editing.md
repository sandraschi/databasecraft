# Relational Canvas and in-place editing

The **Relational Canvas (`F2`)** eliminates both VLOOKUP spreadsheet limits and SQL Cartesian join explosion by compiling visual nested perspectives into sub-millisecond SQLite `json_group_array(json_object(...))` (or PostgreSQL `json_agg(json_build_object(...))`) queries.

![DatabaseCraft Relational Canvas in Daylight skin](../screenshots/02_databasecraft_canvas_daylight.png)

## 1-click relation sprouting and compact joins

- **Nested child tables**: inspect parent entities with plural `1:N` children (for example `customers -> orders -> order_items`) in one continuous visual sheet.
- **Sprout relations**: click any discovered forward (`N:1`) or reverse (`1:N`) foreign key to expand a nested child table, or enable **Compact Joins** to inline human-readable labels (such as `customers.company_name`) instead of raw numeric IDs.
- **Inline rollups**: display real-time `SUM`, `COUNT` and `AVG` rollups directly in parent headers.

## In-place editing, density and column layout

- **Safe cell write-back**: double-click any cell to edit it via bound primary-key parameters, backed by multi-step **Undo / Redo**.
- **Columns & density**: drag column dividers to resize (double-click to reset), drag headers to reorder and recompile the live perspective AST, click headers for tri-state sorting, and choose `Compact`, `Standard` or `Relaxed` density in **Edit -> Preferences**.
