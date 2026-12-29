# DatabaseCraft : aide et guide d'utilisation

Base de données relationnelle en pur Rust, **Canevas relationnel** affranchi de la première forme normale (perspectives imbriquées dans le style de MIT CSAIL *SIEUFERD* / Ultorg) et plateforme de fusion de données entre Crafts (`databasecraft-core`, `databasecraft-store`, `databasecraft-mcp`, `databasecraft-app`).

## 1. Get Started

1. **Lancer l'application de bureau** : exécutez `cargo run -p databasecraft-app -- --control 14113` (ou lancez `databasecraft-app.exe` depuis le menu Démarrer).
2. **Créer un jeu de données de démonstration réaliste** : ouvrez le **Constructeur de domaine** (ou exécutez `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive`) pour remplir une base SQLite `.dbcraft` locale avec des clés étrangères entre plusieurs tables.
3. **Explorer le Canevas relationnel** : ouvrez l'onglet **Canevas relationnel** pour examiner les lignes parentes avec leurs tables enfants `1:N` imbriquées (par exemple `customers -> orders -> order_items`) dans une seule feuille hiérarchique continue, sans duplication cartésienne des lignes.
4. **Déployer des relations et incorporer des agrégats** : cliquez sur n'importe quelle clé étrangère détectée, directe (`N:1`) ou inverse (`1:N`), pour déployer des perspectives enfants ou incorporer des jointures compactes et lisibles, et ajoutez des agrégats `SUM` / `COUNT` / `AVG` en temps réel dans les en-têtes parents.
5. **Modifier en sécurité et publier vers les autres Crafts** : double-cliquez sur les cellules pour les réécrire par clé primaire, avec annulation et rétablissement en plusieurs étapes, puis ouvrez **Export inter-Crafts** pour produire des données hiérarchiques vérifiées destinées à **DesignCraft**, **DeckCraft**, **WordCraft**, **GridCraft** ou **PdfCraft**.

## 2. Functions & Architecture

- **Canevas relationnel et compilateur JSON SQLite (`databasecraft-core/src/canvas.rs`)** : compile les AST des perspectives visuelles imbriquées en requêtes `json_group_array(json_object(...))` pour SQLite 3.38+ en moins d'une milliseconde.
- **Stockage local SQLite et vectoriel (`databasecraft-store`)** : stockage SQLite `.dbcraft` en mode WAL avec application des clés étrangères, recherche plein texte FTS5 et vecteurs de mots hachés dans le même processus (`Cosine`, `DotProduct`, `L2` ; lexicaux, pas un embedding de modèle de langage) avec Reciprocal Rank Fusion (RRF).
- **PostgreSQL et Doltgres (`databasecraft-store/src/pg.rs`)** : Fichier > Se connecter à PostgreSQL / Doltgres (hôte, port, base de données, utilisateur, mot de passe masqué ; jamais enregistré ; "Chiffrement (TLS)" définit le `sslmode` de libpq, avec un fichier CA facultatif), ou `databasecraft-cli <command> --db postgres://user:pass@host:port/db`. Les tables, les colonnes, les clés primaires et étrangères proviennent de l'`information_schema` du schéma courant. Les valeurs sont envoyées comme paramètres texte liés, convertis vers le type réel de chaque colonne. Le Canevas relationnel est compilé en `json_agg(json_build_object(...))` et utilise `ILIKE` pour les filtres insensibles à la casse. L'état indique `engine` (`postgres` ou `doltgres`), la version du serveur et `dolt_version`. Les fonctions propres à SQLite (vecteurs, FTS5, profilage, docteur, récupération, importations, perspectives enregistrées) répondent "only available for SQLite" sur un serveur.
- **Requêtes en langage naturel (`databasecraft-core/src/llm.rs`, `ai.rs`)** : un modèle Ollama local transforme une question en une seule instruction SQLite ; SQLite la compile (sans jamais l'exécuter) et indique si elle est en lecture seule. Paramètres : `DATABASECRAFT_OLLAMA_URL` (par défaut `http://127.0.0.1:11434`), `DATABASECRAFT_NLQ_MODEL` (par défaut : la première famille installée capable d'écrire du code, par ex. `qwen2.5-coder`, jamais un modèle d'embedding ni un modèle `:cloud`), `DATABASECRAFT_NLQ_ENGINE` (`auto`, `llm`, `keyword`). Si aucun modèle n'est joignable, `auto` se rabat sur la correspondance par mots-clés et en donne la raison.
- **Constructeur de domaine clé en main (`blueprints.rs`, `seed.rs`)** : schémas en un clic pour `small_business`, `billing`, `club`, `surgery`, `creative_agency`, Northwind Traders, commerce en ligne, production de films et indicateurs de direction.
- **Surveillance CTO résidente et bus de notifications des Crafts (`notifications.rs`)** : détecte le manque d'espace disque et les modifications anormales de tables habituellement au repos (par ex. `employees`, `roles`) et publie des événements structurés avec niveau de gravité (`info`, `warning`, `critical`, `disaster`).
- **Bus de commandes universel et MCP (`databasecraft-mcp`)** : 100 % des actions de la CLI, de MCP stdio (`MCP 2026-07-28`) et de l'interface de bureau passent par `Command::dispatch` sur le port de contrôle enregistré `14113`.

## 3. Usage (GUI, CLI & MCP)

- **Interface graphique (`databasecraft-app`)** :
  - Barre supérieure de 8 menus : `File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`
  - `Ctrl+K` - Palette de commandes ; `F1` - Raccourcis clavier ; `F5` - Recharger
  - Affichage > Barre latérale / Barre de boutons / Aucun change la navigation ; Affichage > Thème de l'interface choisit un habillage ; Affichage > Langue choisit l'anglais, l'allemand, le français, l'espagnol, le japonais, le coréen ou le chinois (CJK seulement si une police CJK est installée)
  - Le menu Fenêtre énumère chaque vue avec sa touche F (F2 Canevas, F3 Données de table, F4 Console SQL, F6 RAG, F7 Profilage, F8 Docteur, F9 Constructeur, F10 Export, F11 Alertes, F12 Schéma) ; `Ctrl+J` affiche ou masque le volet de chat
  - Rechercher dans les tables (barre latérale) : saisissez des mots pour trouver les lignes qui les contiennent tous, dans toutes les tables ou dans une seule. Les résultats montrent où chaque mot a été trouvé ; "Indexer pour une recherche plus rapide" donne à une table SQLite un index de recherche (plus rapide, classé par pertinence, accents ignorés : "muller" trouve "Müller"), "Supprimer l'index" le retire. CLI : `databasecraft-cli text-search "muller wien" --db shop.dbcraft`, `databasecraft-cli text-index --table customers --db shop.dbcraft`
  - Historique (barre latérale ; serveurs Doltgres uniquement) : cliquez sur un commit pour voir quelles tables il a modifiées, sur une table pour voir les lignes, sur "Qui a modifié cette ligne ?" pour voir qui a défini chaque cellule en dernier. Comparez deux commits ou branches quelconques, ou affichez une table telle qu'elle était à une date (à la fin de cette journée, selon l'horloge du serveur). Les changements faits ici ou ailleurs restent "pas encore validé" jusqu'à ce que quelqu'un les valide ; Valider... les prend tous, avec votre message, après confirmation. CLI (lecture seule, JSON) : `databasecraft-cli history log --db postgres://...`, `history diff --from HEAD~1 --to HEAD --table customers`, `history row customers --key id=4`, `history as-of customers 2026-12-23`
  - Plusieurs changements à la fois, tous ou aucun (CLI et MCP) : `databasecraft-cli batch-insert --table people --records @people.json` insère tous les enregistrements ou aucun ; `databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}, ...]'` exécute les instructions ensemble et les annule toutes si l'une d'elles échoue
  - Vue Schéma, "Comparer avec une autre base de données" : choisissez un fichier, une connexion enregistrée ou saisissez une URL postgres:// pour voir quelles tables, colonnes, clés étrangères et quels index diffèrent ("ici" est la base ouverte, "là-bas" l'autre, qui est seulement lue). Même chose depuis la CLI : `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`
  - Console SQL : "Exporter en CSV..." à côté d'un résultat (aussi Fichier > Export > Exporter le résultat de la requête en CSV) enregistre toutes les lignes du dernier résultat en CSV (UTF-8 avec BOM, pour qu'Excel affiche les caractères accentués ; NULL est un champ vide)
  - Fichier > Connexions enregistrées (la vue Connexions) : conservez des bases de données par nom, ouvrez-en une d'un clic, Tout vérifier pour voir lesquelles sont joignables et saines. Les entrées de serveur ne conservent jamais le mot de passe ; en ouvrir une remplit la boîte de dialogue Se connecter et le demande
  - Paramètres (Édition > Préférences) contient l'habillage, le modèle local et la densité du canevas
  - Faites glisser les séparateurs de colonnes pour changer la largeur (double-cliquez pour la réinitialiser) ; faites glisser les en-têtes pour changer l'ordre et recompiler l'AST de la perspective active.
- **CLI (`databasecraft-cli`)** :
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
- **MCP (`stdio`)** : exécutez `databasecraft-cli mcp` (JSON-RPC 2.0 pur sur `stdout`).

## 4. Tips & Tricks

- **Des jointures compactes plutôt que des clés étrangères brutes** : activez les jointures compactes pour afficher `customers.company_name` directement dans la ligne au lieu de colonnes numériques `customer_id` peu parlantes.
- **Réglage de la densité** : passez d'une densité à l'autre, `Compact`, `Standard` ou `Relaxed`, par exemple pour un tableau de bord de direction affiché 24 h/24 et 7 j/7 sur un second écran.
- **Mise en forme intelligente des cellules** : les colonnes monétaires (`$1,850.00`), les pastilles d'état de commande et de livraison, les chiffres tabulaires et les horodatages à chasse fixe sont mis en forme automatiquement.
- **Essayez d'abord sur des données de démonstration** : `databasecraft-cli seed-demo --name ecommerce` (ou `northwind`,
  `film`, `executive`) remplit une base de données à explorer.
- **L'annulation se fait en plusieurs étapes** : les modifications de cellules sont réécrites par clé primaire, et
  Annuler/Rétablir les parcourt une par une.
- **Vérifier les builds sans GPU** : `cargo run -p databasecraft-app -- --smoke`.

## Importing a Microsoft Access Database

Fichier > **Importer une base Access...** copie un fichier `.mdb` ou `.accdb` dans un nouveau fichier de base de données et l'ouvre. Le fichier Access est seulement lu. S'il a un mot de passe, saisissez-le dans la boîte de dialogue ; il est utilisé une fois et n'est pas enregistré.

Ensuite, un rapport montre ce qui n'a pas été repris à l'identique. Il est enregistré dans le nouveau fichier : Fichier > **Rapport d'importation Access...** l'ouvre de nouveau.

- **Importé :** tables, clés primaires, index uniques et autres, relations qu'Access applique (avec leurs règles de cascade), valeurs par défaut simples.
- **Importé sous une forme modifiée :** colonnes calculées (les valeurs, pas la formule), champs à plusieurs valeurs (une liste JSON), pièces jointes (les fichiers vont dans une table nommée `<Table>_<Column>`), colonnes Monétaire ou Décimal avec une valeur trop longue pour un nombre SQLite (conservées sous forme de texte, donc les tris et les sommes sur ces colonnes exigent un CAST).
- **Non importé :** tables liées (le rapport indique vers quel fichier ou serveur elles pointent ; importez aussi ce fichier), règles de validation, relations qu'Access n'applique pas, formulaires, états et macros.
- **À lire et à copier seulement :** requêtes enregistrées et code VBA. Ils ne s'exécutent pas ici.

Les anciens fichiers `.mdb` avec un mot de passe de base de données s'ouvrent sans le demander : ce format ne chiffre pas les données.

CLI : `databasecraft-cli import-access old.accdb --to new.dbcraft` affiche le rapport en JSON. Un mot de passe est lu dans la variable d'environnement `DATABASECRAFT_ACCESS_PASSWORD`.

## 5. Common Pitfalls & Safety

- **Aucun unwrap** : l'espace de travail est compilé avec `#![deny(clippy::unwrap_used)]` ; chaque échec renvoie une erreur typée `DatabaseCraftError`.
- **Audit des tables au repos** : modifier des tables qui changent rarement (`employees`, `roles`) déclenche automatiquement des notifications d'audit de la surveillance CTO.
- **Vérification CI sans écran** : vérifiez toujours les builds de bureau sans GPU avec `cargo run -p databasecraft-app -- --smoke`.

## 6. Planned Extensions

- **Analyses DuckDB** sur Parquet/CSV et **MySQL/Dolt** à la demande.
- **De vrais embeddings sémantiques** via un modèle Ollama local, à côté des vecteurs lexicaux hachés.
- Une option **trousseau de clés du système** pour les mots de passe de serveur.
- **Appel d'outils dans le chat** avec des cartes de confirmation pour les écritures (aujourd'hui, le volet de chat répond aux questions et ne modifie jamais les données).

## 7. Other Crafts

- **DesignCraft** : doubles pages de catalogue à partir de `db_export_merge --target designcraft`.
- **DeckCraft** : diapositives pour le conseil d'administration à partir de requêtes de perspective.
- **WordCraft** : contrats en publipostage à partir des lignes de clients et de commandes.
- **GridCraft** : exports en forme de feuille de calcul à partir de résultats de requête à plat.
- **PdfCraft** : instantanés prêts à imprimer via des exports Datasette.
- Limites : DatabaseCraft ne modifie jamais les fichiers d'un autre Craft ; il transmet des données et du JSON que l'autre Craft met en forme.

## 8. Deep Docs & Crate Sub-READMEs

- Documentation des crates : [databasecraft-core](crates/databasecraft-core/README.md), [databasecraft-store](crates/databasecraft-store/README.md), [databasecraft-mcp](crates/databasecraft-mcp/README.md), [databasecraft-app](crates/databasecraft-app/README.md)
- Documentation d'architecture : [Canevas relationnel pour CFO](docs/CFO_RELATIONAL_CANVAS.md), [Surveillance CTO résidente](docs/CTO_RESIDENT_WATCHDOG.md), [PRD](docs/PRD.md), [Flux entre Crafts](docs/CROSS_CRAFT_FLOWS.md), [Fonction RAG](docs/RAG_FACILITY.md)
