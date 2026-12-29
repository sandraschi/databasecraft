# DatabaseCraft: ayuda y guía de uso

Base de datos relacional en Rust puro, **Lienzo relacional** sin primera forma normal (perspectivas anidadas al estilo de MIT CSAIL *SIEUFERD* / Ultorg) y plataforma para combinar datos entre Crafts (`databasecraft-core`, `databasecraft-store`, `databasecraft-mcp`, `databasecraft-app`).

## 1. Get Started

1. **Iniciar la aplicación de escritorio**: ejecute `cargo run -p databasecraft-app -- --control 14113` (o inicie `databasecraft-app.exe` desde el menú Inicio).
2. **Crear un conjunto de datos de demostración realista**: abra el **Constructor de dominio** (o ejecute `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive`) para llenar una base de datos SQLite `.dbcraft` local con claves foráneas entre varias tablas.
3. **Explorar el Lienzo relacional**: abra la pestaña **Lienzo relacional** para examinar las filas principales con sus tablas secundarias `1:N` anidadas (por ejemplo `customers -> orders -> order_items`) en una sola hoja jerárquica continua, sin duplicación cartesiana de filas.
4. **Desplegar relaciones e incluir agregados en línea**: haga clic en cualquier clave foránea detectada, directa (`N:1`) o inversa (`1:N`), para desplegar perspectivas secundarias o incluir en línea uniones compactas y legibles, y añada agregados `SUM` / `COUNT` / `AVG` en tiempo real en los encabezados principales.
5. **Editar con seguridad y publicar en otros Crafts**: haga doble clic en las celdas para guardar los cambios por clave primaria, con Deshacer/Rehacer de varios pasos, y luego abra **Exportación entre Crafts** para generar datos jerárquicos verificados para **DesignCraft**, **DeckCraft**, **WordCraft**, **GridCraft** o **PdfCraft**.

## 2. Functions & Architecture

- **Lienzo relacional y compilador JSON de SQLite (`databasecraft-core/src/canvas.rs`)**: compila los AST de las perspectivas visuales anidadas en consultas `json_group_array(json_object(...))` para SQLite 3.38+ en menos de un milisegundo.
- **Almacén local SQLite y vectorial (`databasecraft-store`)**: almacenamiento SQLite `.dbcraft` en modo WAL con claves foráneas obligatorias, búsqueda de texto completo FTS5 y vectores de palabras con hash en el mismo proceso (`Cosine`, `DotProduct`, `L2`; léxicos, no un embedding de un modelo de lenguaje) con Reciprocal Rank Fusion (RRF).
- **PostgreSQL y Doltgres (`databasecraft-store/src/pg.rs`)**: Archivo > Conectar a PostgreSQL / Doltgres (host, puerto, base de datos, usuario, contraseña oculta; nunca se guarda; "Cifrado (TLS)" define el `sslmode` de libpq, con un archivo CA opcional), o `databasecraft-cli <command> --db postgres://user:pass@host:port/db`. Las tablas, las columnas y las claves primarias y foráneas provienen del `information_schema` del esquema actual. Los valores se envían como parámetros de texto vinculados y se convierten al tipo real de cada columna. El Lienzo relacional se compila a `json_agg(json_build_object(...))` y usa `ILIKE` para los filtros que no distinguen mayúsculas de minúsculas. El estado indica `engine` (`postgres` o `doltgres`), la versión del servidor y `dolt_version`. Las funciones exclusivas de SQLite (vectores, FTS5, perfil de datos, Doctor, rescate, importaciones, perspectivas guardadas) responden "only available for SQLite" en un servidor.
- **Consultas en lenguaje natural (`databasecraft-core/src/llm.rs`, `ai.rs`)**: un modelo local de Ollama convierte una pregunta en una sola instrucción SQLite; SQLite la compila (nunca la ejecuta) e indica si es de solo lectura. Ajustes: `DATABASECRAFT_OLLAMA_URL` (valor predeterminado: `http://127.0.0.1:11434`), `DATABASECRAFT_NLQ_MODEL` (valor predeterminado: la primera familia instalada capaz de escribir código, p. ej. `qwen2.5-coder`, nunca un modelo de embedding ni un modelo `:cloud`), `DATABASECRAFT_NLQ_ENGINE` (`auto`, `llm`, `keyword`). Si no hay ningún modelo accesible, `auto` recurre a la coincidencia por palabras clave e indica el motivo.
- **Constructor de dominio listo para usar (`blueprints.rs`, `seed.rs`)**: esquemas con un clic para `small_business`, `billing`, `club`, `surgery`, `creative_agency`, Northwind Traders, comercio electrónico, producción cinematográfica e indicadores de dirección.
- **Vigilancia CTO residente y bus de notificaciones de los Crafts (`notifications.rs`)**: detecta la falta de espacio en disco y los cambios anómalos en tablas normalmente inactivas (p. ej. `employees`, `roles`) y publica eventos estructurados con nivel de gravedad (`info`, `warning`, `critical`, `disaster`).
- **Bus de comandos universal y MCP (`databasecraft-mcp`)**: el 100 % de las acciones de la CLI, de MCP stdio (`MCP 2026-07-28`) y de la interfaz de escritorio se ejecuta mediante `Command::dispatch` en el puerto de control registrado `14113`.

## 3. Usage (GUI, CLI & MCP)

- **Interfaz gráfica (`databasecraft-app`)**:
  - Barra superior de 8 menús: `File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`
  - `Ctrl+K` - Paleta de comandos; `F1` - Atajos de teclado; `F5` - Recargar
  - Ver > Barra lateral / Barra de botones / Ninguno cambia la navegación; Ver > Tema de la interfaz elige un aspecto; Ver > Idioma elige inglés, alemán, francés, español, japonés, coreano o chino (CJK solo si hay instalada una fuente CJK)
  - El menú Ventana muestra todas las vistas con su tecla F (F2 Lienzo, F3 Datos de tabla, F4 Consola SQL, F6 RAG, F7 Perfil de datos, F8 Doctor, F9 Constructor, F10 Exportación, F11 Alertas, F12 Esquema); `Ctrl+J` muestra u oculta el panel de chat
  - Buscar en tablas (barra lateral): escriba palabras para encontrar las filas que las contienen todas, en todas las tablas o en una sola. Los resultados muestran dónde coincidió cada palabra; "Indexar para buscar más rápido" da a una tabla SQLite un índice de búsqueda (más rápido, ordenado por relevancia, sin tener en cuenta los acentos: "muller" encuentra "Müller"), "Quitar índice" lo elimina. CLI: `databasecraft-cli text-search "muller wien" --db shop.dbcraft`, `databasecraft-cli text-index --table customers --db shop.dbcraft`
  - Historial (barra lateral; solo servidores Doltgres): haga clic en un commit para ver qué tablas cambió, en una tabla para ver las filas, en "¿Quién cambió esta fila?" para ver quién modificó cada celda por última vez. Compare dos commits o ramas cualesquiera, o muestre una tabla tal como estaba en una fecha (al final de ese día, según el reloj del servidor). Los cambios hechos aquí o en otro lugar quedan "sin confirmar" hasta que alguien los confirme; Confirmar... los incluye todos, con su mensaje, después de preguntar. CLI (solo lectura, JSON): `databasecraft-cli history log --db postgres://...`, `history diff --from HEAD~1 --to HEAD --table customers`, `history row customers --key id=4`, `history as-of customers 2026-12-23`
  - Muchos cambios a la vez, todos o ninguno (CLI y MCP): `databasecraft-cli batch-insert --table people --records @people.json` inserta todos los registros o ninguno; `databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}, ...]'` ejecuta las instrucciones juntas y las revierte todas si una falla
  - Vista Esquema, "Comparar con otra base de datos": elija un archivo, una conexión guardada o escriba una URL postgres:// para ver qué tablas, columnas, claves foráneas e índices difieren ("aquí" es la base de datos abierta, "allí" la otra, que solo se lee). Lo mismo desde la CLI: `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`
  - Consola SQL: "Exportar CSV..." junto a un resultado (también Archivo > Exportar > Exportar resultado de la consulta como CSV) guarda todas las filas del último resultado como CSV (UTF-8 con BOM, para que Excel muestre los caracteres acentuados; NULL es un campo vacío)
  - Archivo > Conexiones guardadas (la vista Conexiones): guarde bases de datos por nombre, abra una con un clic, Comprobar todas para ver cuáles están accesibles y en buen estado. Las entradas de servidor nunca guardan la contraseña; al abrir una se rellena el cuadro de diálogo Conectar y se le pide
  - Ajustes (Editar > Preferencias) contiene el aspecto, el modelo local y la densidad del lienzo
  - Arrastre los separadores de columna para cambiar el ancho (doble clic para restablecerlo); arrastre los encabezados para cambiar el orden y recompilar el AST de la perspectiva activa.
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
- **MCP (`stdio`)**: ejecute `databasecraft-cli mcp` (JSON-RPC 2.0 puro en `stdout`).

## 4. Tips & Tricks

- **Uniones compactas en lugar de claves foráneas sin procesar**: active las uniones compactas para mostrar `customers.company_name` directamente en línea en vez de columnas numéricas `customer_id` poco claras.
- **Control de densidad**: cambie entre las densidades `Compact`, `Standard` y `Relaxed`, por ejemplo para un panel de dirección visible las 24 horas, los 7 días de la semana, en un segundo monitor.
- **Formato inteligente de celdas**: las columnas de moneda (`$1,850.00`), las etiquetas de estado de pedidos y entregas, las cifras tabulares y las marcas de tiempo en letra monoespaciada reciben su formato automáticamente.
- **Pruebe primero con datos de demostración**: `databasecraft-cli seed-demo --name ecommerce` (o `northwind`,
  `film`, `executive`) llena una base de datos para explorar.
- **Deshacer tiene varios pasos**: los cambios de celdas se guardan por clave primaria, y Deshacer/Rehacer los recorre
  uno por uno.
- **Comprobar compilaciones sin GPU**: `cargo run -p databasecraft-app -- --smoke`.

## Importing a Microsoft Access Database

Archivo > **Importar base de datos de Access...** copia un archivo `.mdb` o `.accdb` en un nuevo archivo de base de datos y lo abre. El archivo de Access solo se lee. Si tiene contraseña, escríbala en el cuadro de diálogo; se usa una vez y no se guarda.

Después, un informe muestra lo que no se trasladó con exactitud. Se guarda dentro del archivo nuevo: Archivo > **Informe de importación de Access...** lo abre de nuevo.

- **Importado:** tablas, claves primarias, índices únicos y de otro tipo, relaciones que Access exige (con sus reglas en cascada), valores predeterminados sencillos.
- **Importado con cambios:** columnas calculadas (los valores, no la fórmula), campos multivalor (una lista JSON), datos adjuntos (los archivos van a una tabla llamada `<Table>_<Column>`), columnas de tipo Moneda o Decimal con un valor demasiado largo para un número de SQLite (se conservan como texto, por lo que ordenarlas y sumarlas requiere un CAST).
- **No importado:** tablas vinculadas (el informe indica a qué archivo o servidor apuntan; importe también ese archivo), reglas de validación, relaciones que Access no exige, formularios, informes y macros.
- **Solo para leer y copiar:** consultas guardadas y código VBA. Aquí no se ejecutan.

Los archivos `.mdb` antiguos con contraseña de base de datos se abren sin pedirla: ese formato no cifra los datos.

CLI: `databasecraft-cli import-access old.accdb --to new.dbcraft` muestra el informe como JSON. La contraseña se lee de la variable de entorno `DATABASECRAFT_ACCESS_PASSWORD`.

## 5. Common Pitfalls & Safety

- **Cero unwrap**: el espacio de trabajo se compila con `#![deny(clippy::unwrap_used)]`; cada fallo devuelve un `DatabaseCraftError` tipado.
- **Auditoría de tablas inactivas**: modificar tablas que cambian poco (`employees`, `roles`) activa automáticamente notificaciones de auditoría de la vigilancia CTO.
- **Verificación de CI sin pantalla**: verifique siempre las compilaciones de escritorio sin GPU con `cargo run -p databasecraft-app -- --smoke`.

## 6. Planned Extensions

- **Análisis con DuckDB** sobre Parquet/CSV y **MySQL/Dolt** bajo demanda.
- **Embeddings semánticos reales** mediante un modelo local de Ollama, junto a los vectores léxicos con hash.
- Una opción de **llavero del sistema operativo** para las contraseñas de servidor.
- **Llamada a herramientas en el chat** con tarjetas de confirmación para las escrituras (hoy el panel de chat responde preguntas y nunca cambia datos).

## 7. Other Crafts

- **DesignCraft**: páginas de catálogo a partir de `db_export_merge --target designcraft`.
- **DeckCraft**: diapositivas para el consejo de administración a partir de consultas de perspectiva.
- **WordCraft**: contratos por combinación de correspondencia a partir de filas de clientes y pedidos.
- **GridCraft**: exportaciones en forma de hoja de cálculo de resultados de consulta planos.
- **PdfCraft**: instantáneas listas para imprimir mediante exportaciones de Datasette.
- Límites: DatabaseCraft nunca edita los archivos de otro Craft; entrega datos y JSON que el otro Craft presenta.

## 8. Deep Docs & Crate Sub-READMEs

- Documentación de los crates: [databasecraft-core](crates/databasecraft-core/README.md), [databasecraft-store](crates/databasecraft-store/README.md), [databasecraft-mcp](crates/databasecraft-mcp/README.md), [databasecraft-app](crates/databasecraft-app/README.md)
- Documentación de arquitectura: [Lienzo relacional para CFO](docs/CFO_RELATIONAL_CANVAS.md), [Vigilancia CTO residente](docs/CTO_RESIDENT_WATCHDOG.md), [PRD](docs/PRD.md), [Flujos entre Crafts](docs/CROSS_CRAFT_FLOWS.md), [Función RAG](docs/RAG_FACILITY.md)
