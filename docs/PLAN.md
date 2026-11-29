---
layout: default
title: PLAN (original plan, FR)
---

Mission : construire `greader-compat-checker`, une testsuite de conformance AUTONOME pour l'API
Google Reader (GReader), en Rust, publiée comme crate (lib + CLI). Elle teste N'IMPORTE QUEL
serveur compatible GReader en boîte noire, en étant TOTALEMENT AGNOSTIQUE DES CIBLES :
aucune connaissance d'un serveur en particulier, aucun accès à une API non-GReader de la
cible, aucun démarrage ni initialisation d'outil. Toute la logique spécifique aux cibles
vit dans des scripts orchestrateurs séparés.

## 0. Frontière d'agnosticisme (règles non négociables)

greader-compat-checker :
- Ne parle QUE le protocole GReader (ClientLogin, /reader/api/0/*, le header GoogleLogin,
  le T token) et le HTTP minimal pour servir ses propres flux de fixture.
- N'appelle JAMAIS une API non-GReader de la cible : pas d'endpoint d'admin, de setup,
  de refresh, d'OPML interne, de healthcheck applicatif, rien. Si une action ne peut pas
  se faire via GReader (ex: rafraîchir les flux), le checker attend et poll via GReader.
- Ne sait PAS démarrer, arrêter, configurer ou initialiser un serveur : pas de docker,
  pas de "pousse le bouton refresh de FreshRSS", pas de compte admin par défaut
  d'un outil en dur.
- N'embarque AUCUN nom d'outil dans son code : ni FreshRSS, ni Miniflux, ni Kipple, ni
  chyroc/greader. Les règles embarquées sont des règles de SPEC (taguées [GR]/[RS]/[DAVD]/[K]
  comme références de la règle, ce qui est de la traçabilité, pas du couplage).
- Reçoit tout de l'extérieur : base URL, préfixe, identifiants, URL des fixtures vue par
  la cible. S'il devine quelque chose (ex: le préfixe), c'est par sondage générique
  d'endpoints GReader, jamais par nom d'outil.

## 1. Sources de spécification (à lire avant tout code)

La rétro-spec de référence :
- https://www.davd.io/posts/2025-02-05-reimplementing-google-reader-api-in-2025/
  (rétro-spec écrite en 2025 après reverse-engineering, orientée "ce qui marche avec les
  vrais clients : Reeder 5/Classic, NewsFlash". Base de la table de règles.)

Les implémentations de référence (extraire les règles effectives, pas seulement la théorie) :
- Kipple (Go, MIT) : https://github.com/WPTK/Kipple → internal/greader/
  Lire : conformance_test.go, conformance_auth_test.go, conformance_subs_test.go,
  conformance_edit_test.go, conformance_streams_test.go, conformance_cors_test.go,
  form_test.go, harness_test.go, docs/compatibility.md
  Convention d'annotations : [GR] = Google Reader historique, [RS] = FreshRSS/Miniflux,
  [K §x] = choix propre à Kipple.
- FreshRSS (PHP) : https://github.com/FreshRSS/FreshRSS/blob/edge/p/api/greader.php
  + https://freshrss.github.io/FreshRSS/en/developers/06_GoogleReader_API.html
  (FreshRSS n'a pas de testsuite Greader ; greader.php est la source de vérité.)
- Miniflux (Go) : https://miniflux.app/docs/google_reader.html + le code source
  https://github.com/miniflux/v2 (dossier greader).
- chyroc/greader (Go, Apache-2.0) : https://github.com/chyroc/greader → greader_api/
  (implémentation minimaliste, utile pour les divergences).

## 2. Livrable : un crate publiable

- Nom : greader-compat-checker. Lib + bin dans le même crate (ou workspace lib+cli).
- La lib expose : un client GReader typé (ClientLogin, token, streams, subs, edit-tag...),
  les fixtures RSS/Atom déterministes, la table de règles (publique, sérialisable),
  le moteur d'exécution (Runner) et le modèle de rapport. Utilisable comme dépendance
  dans n'importe quel projet Rust (ex: pour tester son propre serveur dans ses tests
  d'intégration, y compris avec un serveur mock en mémoire).
- Le bin : CLI qui lance la suite contre un serveur déjà démarré et initialisé.
- Qualité crate : README complet, doc rustdoc avec exemples, LICENSE MIT, semver,
  CI (fmt, clippy -D warnings, tests, cargo publish --dry-run), pas de dépendance
  à un serveur en dur, tout configurable par argument/env.

## 3. CLI

greader-compat-checker --base-url <url> --user <u> --password <p> [--prefix <path>]
  [--fixture-port <p>] [--fixture-host <host>] [--refresh-timeout <s>]
  [--filter <rule-id>...] [--quick] [--tolerant|--strict] [--report-dir <dir>]
  [--format json,html,console] [--label <nom>]

- --base-url : l'URL PUBLIQUE du serveur cible, telle que le checker la voit.
- --prefix : préfixe du chemin GReader. S'il est omis : détection générique par sondage
  d'endpoints GReader (essai de chemins plausibles, ou utilisation du chemin fourni
  dans base-url). Aucune table d'outils.
- --fixture-port : port d'écoute du serveur de fixtures. DÉFAUT : PORT ALÉATOIRE LIBRE
  (port 0 laissé au choix de l'OS, le port choisi est affiché). Permet de lancer
  plusieurs checkers en parallèle sans conflit ; un port fixe reste possible pour
  les usages avec pare-feu.
- --fixture-host : l'adresse sous laquelle la CIBLE voit les flux de fixture
  (ex: host.docker.internal, IP LAN). Le checker écoute sur 0.0.0.0:<fixture-port>
  et, si --fixture-host est fourni, l'affiche à l'utilisateur.
- --refresh-timeout : délai max que le checker accorde à la cible pour ramener les items
  des fixtures. Le script orchestrateur passe une valeur cohérente avec l'intervalle de
  relevé qu'il a configuré à l'init (voir section 7).
- --quick : mode rapide (~2-3 min au lieu de ~10-15). Skip les règles qui nécessitent
  un DEUXIÈME relevé de flux après le premier (détection de nouveaux items publiés à
  posteriori, mises à jour d'items existants) : ces règles sont marquées "skip
  (nécessite --full)" dans le rapport, pas d'échec. Tout le reste (auth, subs, streams,
  edit-tag, formats, divergences) s'exécute normalement : le mode quick reste une
  vraie validation, pas une démo.
- --label : nom affiché dans le rapport (libre, fourni par le script orchestrateur).
- Exit code : 0 = toutes les règles de base [GR] passent (les warnings et les skips de
  --quick ne comptent pas) ; 1 = au moins un échec (fail/error) ; 2 = serveur GReader
  injoignable ; 3 = setup impossible via GReader (abonnement aux fixtures échoué,
  timeout refresh).

## 4. Le seeding en boîte noire (point critique)

La suite sert elle-même des flux de fixture sur localhost (serveur HTTP intégré à la lib) :
- Fixtures déterministes calquées sur la confLib de Kipple : flux "tech" (RSS 2.0),
  "news" (RSS 2.0), "loose" (Atom), 7 items à dates de publication fixes et espacées,
  GUID stables, contenus identifiables.
- Abonnement du serveur cible UNIQUEMENT via /reader/api/0/subscription/quickAdd,
  vers http://<fixture-host>:<fixture-port>/fixtures/...
- Attente des items : poll de stream/items/ids via GReader jusqu'à voir les items
  attendus, avec timeout configurable (--refresh-timeout). Le checker ne déclenche
  JAMAIS le refresh lui-même : la cible doit avoir un intervalle de relevé des flux
  assez court, configuré AVANT le lancement du checker par le script orchestrateur.
- En mode complet (sans --quick), certaines règles publient DE NOUVEAUX items dans les
  fixtures APRÈS le premier relevé, puis attendent le relevé suivant pour vérifier que
  la cible les détecte : c'est ce qui distingue les règles full-only, taggées comme
  telles dans la table (colonne "requires_second_refresh").
- Aucune assertion ne dépend d'un ID numérique littéral : les item IDs sont obtenus via
  l'API et comparés en ensembles et en relations d'ordre.

## 5. Table de règles (le cœur de la conformité)

AVANT de coder : produire une table plate extraite des sources de la section 1, une ligne par
règle vérifiable :
  rule_id | endpoint | méthode | règle précise | référence ([GR]/[RS]/[DAVD §x]/[K]) |
  source (fichier+fonction ou section) | catégorie (auth, subs, streams, items, edit,
  limits) | requires_second_refresh (oui/non)
- Couvrir TOUTES les règles de la rétro-spec davd.io (login, tokens, subscription list,
  fetching items, starred/read), plus les règles [GR]/[RS] des tests Go de Kipple, plus les
  cas limites documentés : ClientLogin parsé sur le premier '=', T trimé, header
  Authorization insensible à la casse, "OK" en réponse d'écriture, toutes les formes d'item
  ID (décimal, hexa, tag:google.com,2005:reader/item/<base16>), continuation c, ot/nt en
  secondes vs ms, xt exclusions, mark-all-as-read avec ts, edit-tag en batch, CORS.
- La table inclut aussi les DIVERGENCES CONNUES entre serveurs (celles listées dans
  compatibility.md de Kipple et celles découvertes pendant la validation) : une divergence
  connue = comportement observable différent d'un serveur à l'autre, documenté, avec pour
  chacune : les serveurs concernés, le comportement de chaque serveur, et le comportement
  attendu par les clients réels.

### 5.1 Validation de cohérence de la table (avant implémentation)

Les sources de la section 1 vont se contredire : chaque implémentation a ses écarts, et
la rétro-spec elle-même décrit des choix qui ne sont pas ceux de FreshRSS ou de Miniflux.
La table ne doit PAS contenir de règles contradictoires silencieusement fusionnées :
1. Par endpoint/paramètre, croiser systématiquement ce que dit chaque source
   (davd.io, Kipple, greader.php, Miniflux, chyroc) : même assertion sur le format de
   réponse, les valeurs par défaut, les unités de temps, les statuts d'erreur, les
   formes d'ID, le comportement en cas de paramètre absent vs vide.
2. Toute contradiction devient soit (a) une entrée de la table des DIVERGENCES CONNUES
   (les serveurs se comportent différemment, la règle du checker est alors la règle
   majoritaire/attendue par les clients, et l'écart est un warning pour le serveur
   minoritaire), soit (b) une décision de règle explicite si une seule lecture est
   correcte (ex: une source est buguée, le démontrer en citant les autres).
3. Produire un document docs/tables/conflicts.md qui liste chaque contradiction trouvée,
   les positions de chaque source, et la décision prise (règle retenue ou divergence).
   Les contradictions non résolues sont soumises à ma décision.
4. Critère d'acceptation de la table : zéro règle contradictoire non documentée ;
   pour chaque endpoint, l'ensemble {règles + divergences} décrit un comportement
   cohérent pour un client qui vise la compatibilité maximale.
- Valider la table + conflicts.md avec moi avant d'implémenter. Cette table est aussi un
  livrable public (module rules de la lib + doc) : c'est LA spec GReader consolidée.

## 6. Exécution, statuts et rapport

Chaque règle exécutée produit un statut :
- pass : le serveur est conforme à la règle.
- warning : le serveur diverge de la référence, MAIS la divergence est connue et documentée
  dans la table. Sémantique exacte : "pas une erreur, mais un client qui vise une
  compatibilité à 100% avec ce serveur doit gérer ce comportement". Le warning inclut :
  la règle, le comportement observé du serveur, le comportement des autres serveurs,
  et la citation de la source de la divergence.
- fail : le serveur ne respecte pas une règle [GR] de base, sans divergence documentée.
- error : la règle n'a pas pu être vérifiée (erreur technique, prérequis manquant).
- skip : règle non applicable (endpoint absent), ou sautée volontairement par --quick
  (le rapport indique alors "skip (nécessite le mode complet)").
En mode strict uniquement (--strict), les warnings deviennent des échecs.

Rapports (dans --report-dir) :
- report.json : complet, machine-readable, par règle + score de conformité par catégorie,
  en comptant séparément pass / warning / fail / skip, avec la mention du mode (quick/full)
  dans l'en-tête.
- report.html : autoporteur (CSS inline, aucun asset externe), table par catégorie,
  badges pass/warning/fail/skip, détail repliable des échecs ET des warnings (warning très
  visible : badge orange, pas noyé dans le vert), en-tête avec label/serveur/date/mode/score.
- Console : résumé (score global, échecs par catégorie, nombre et liste des warnings,
  phrase du type "X divergences connues : un client visant une compatibilité à 100%
  doit les prendre en compte", liste des règles sautées si --quick) + chemin des rapports.
Toute règle qui échoue sur TOUS les serveurs de référence est probablement un bug de la
testsuite : la distinguer (catégorie "suite-bug", pas "serveur non conforme").

## 7. Scripts orchestrateurs par cible (targets/)

La connaissance des cibles vit EXCLUSIVEMENT ici, un dossier par cible :
targets/<nom>/{up.sh, down.sh, run.sh, README.md} (ou un run.sh qui fait tout).
Chaque orchestrateur, dans l'ordre :
1. docker run de l'outil (et ses dépendances : Postgres pour Miniflux, MySQL pour
   chyroc/greader) SANS volume monté, réseau dédié, tout est jetable. Le port hôte
   exposé par le conteneur est choisi ALÉATOIREMENT LIBRE (pour permettre le
   parallélisme), et les conteneurs d'une même cible se parlent par leur réseau dédié.
2. Attente de disponibilité (healthcheck de l'outil, via ses moyens propres).
3. Init, dont OBLIGATOIREMENT la configuration d'un INTERVALLE DE RELEVÉ DE FLUX COURT
   (le défaut est souvent 1h, beaucoup trop long pour la validation) :
   régler le plus court intervalle que l'outil accepte, globalement et/ou au niveau du
   compte/du flux au moment de l'abonnement, pour que le checker voie les items des
   fixtures en quelques minutes au plus. Exemples de mécanismes (à vérifier dans la doc
   de chaque outil) : FreshRSS a un intervalle de refresh par flux (accepte quelques
   minutes, config "ttl" / cron ou paramètre par abonnement) ; Miniflux a un polling
   frequency par feed, jusqu'à 1 minute ; Kipple et chyroc/greader : voir leur doc.
   Documenter dans le README de la cible la valeur retenue et pourquoi (le minimum
   autorisé par l'outil).
   L'init configure aussi : création du compte admin, activation de l'API GReader,
   génération du mot de passe API, via les moyens propres à l'outil (CLI interne, curl
   sur son API admin, variables d'env au démarrage).
4. Lancement de greader-compat-checker avec les bons arguments : base URL publique (le
   port aléatoire choisi en 1), identifiants API créés à l'étape 3, fixture-host (ex:
   host.docker.internal ou IP hôte ; le port de fixture est ALÉATOIRE par défaut, donc
   parallélisable sans précaution), refresh-timeout cohérent avec l'intervalle configuré
   (règle de cohérence : refresh-timeout >= 3x l'intervalle de relevé + marge), mode
   quick ou complet selon l'invocation, label (ex: "FreshRSS 1.26").
5. Récupération du rapport (report.json/html) dans targets/<nom>/reports/.
6. Nettoyage : docker rm -f, suppression du réseau, rien n'est persisté.

Quatre orchestrateurs à fournir :
- targets/freshrss/ : image freshrss/freshrss, API sur /api/greader.php, compte + mot de
  passe API via le CLI interne du conteneur ou curl sur l'installateur web ; intervalle
  de refresh des flux réduit à quelques minutes dès l'init (par défaut global ou par
  abonnement).
- targets/miniflux/ : image miniflux/miniflux + conteneur Postgres (CREATE DATABASE,
  CREATE EXTENSION hstore), API sur /greader comme documenté sur
  https://miniflux.app/docs/google_reader.html ; polling frequency réduit (le minimum
  autorisé, ~1 minute).
- targets/kipple/ : https://github.com/WPTK/Kipple (image officielle, voir Dockerfile
  et docker-compose.example.yml pour les variables requises) ; régler l'intervalle de
  relevé au minimum si configurable.
- targets/chyroc-greader/ : image ghcr.io/chyroc/greader:latest + conteneur MySQL
  (variables MYSQL_*, ADMIN_USERNAME, ADMIN_PASSWORD), API sur /api/greader
  (voir son README ; backend MySQL + register) ; idem intervalle.

### 7.1 Exécution parallèle des cibles (targets/run-all.sh)

Fournir targets/run-all.sh [--quick] [--jobs N] [--only <cible>[,<cible>...]] qui lance
les orchestrateurs en PARALLÈLE : chaque cible est indépendante (conteneur jetable,
réseau docker dédié, port hôte aléatoire, port de fixture aléatoire, rapports dans son
propre dossier) donc aucune contention sauf les ressources machine. --jobs limite le
nombre de cibles simultanées (défaut : toutes). Le script agrège à la fin un résumé
multi-cibles : une ligne par cible (score, échecs, warnings) et, si une règle échoue
sur TOUTES les cibles, la mention "probable suite-bug". Les rapports détaillés restent
dans targets/<nom>/reports/.

Critère de réussite de la validation : chaque orchestrateur démarre, init (avec refresh
rapide configuré), lance le checker, le rapport ne remonte aucune erreur (les warnings
sont attendus et bienvenus : une bizarrerie propre à l'outil devient une divergence
documentée dans la table), puis nettoie. La durée totale du run de validation ne doit
pas dépendre d'un refresh d'une heure : si l'outil impose un minimum trop long, le
documenter dans son README et utiliser la valeur minimum possible. En mode --quick
parallèle, la validation des 4 cibles doit tenir en quelques minutes.
Chaque dossier target/ contient son README avec les commandes exactes pour reproduire.

## 8. Démarrage

1. Fetch et lecture des sources (section 1) : raw.githubusercontent.com pour les fichiers Go.
2. Produire la table de règles + divergences connues + docs/tables/conflicts.md (sections 5 et
   5.1) et me la faire valider, contradictions résolues ou soumises à décision.
3. Workspace Rust : lib (client, fixtures, rules, runner, report) + bin (CLI).
4. Tests unitaires de la lib (fixtures servies, client, parsing) + tests d'intégration
   avec un serveur mock minimal (uniquement pour la CI du crate, pas dans targets/).
5. Écrire les 4 orchestrateurs targets/ + targets/run-all.sh (parallèle) et valider la
   chaîne complète sur chacun, en quick d'abord puis en complet, itération jusqu'à
   zéro faux positif ; chaque bizarrerie découverte sur une cible alimente la table des
   divergences (et devient un warning, pas un échec) ; toute contradiction entre sources
   découverte à ce stade remonte dans conflicts.md selon le processus 5.1.
6. Finition crate : docs, README avec les 4 rapports d'exemple, CI, ready to publish.