# État des lieux — Seaow Music

Audit du dépôt `https://github.com/aurelienclosson/Music`, branche `main` (`c370b4a`, 26 décembre 2026), réalisé le 1er janvier 2027. Documentation uniquement : aucun changement de code, aucun secret.

Ce document décrit ce que le produit fait aujourd’hui, comment il est construit, ce qui tient, ce qui est à moitié fait, ce qui casse, l’état de `2.5.0-nightly`, et ce qui dépend d’une infrastructure qui n’existe plus. La proposition d’intégration streaming est dans [architecture-streaming.md](./architecture-streaming.md).

## 1. En une phrase

Seaow Music est un lecteur multiplateforme (Android, Windows, Linux) qui lit le catalogue **YouTube Music** via l’API interne InnerTube, avec un cœur Rust partagé, des clients Flutter / natifs, et quatre petits services Node auto-hébergés pour la vitrine, les mises à jour, Listen Together et Seaow Connect.

Le dépôt **n’héberge aucun catalogue audio**. Toute la musique vient de YouTube. C’est le point de départ de la demande d’Aurélien : se brancher sur les services existants plutôt que d’héberger un catalogue. Aujourd’hui le branchement existe déjà, mais par une voie non officielle.

La version publiée sur `main` est **2.4.10**. La dernière GitHub Release est `v2.4.10` (22 décembre 2026). Les guides `docs/architecture.md`, `docs/desktop.md` et `docs/mobile.md` parlent encore de **2.4.0** : la documentation de `main` est en retard sur le code.

## 2. Ce que le produit fait

Fonctions présentes dans le code de `main` :

- Connexion Google / YouTube Music (cookies de session, signature `SAPISIDHASH`), multi-comptes.
- Accueil, explorer, recherche, albums, artistes, playlists, titres likés, historique, humeurs.
- Lecture audio, file d’attente, aléatoire Fisher-Yates, égaliseur 10 bandes, normalisation de loudness, fondu enchaîné.
- Paroles synchronisées (YouTube Music, puis repli LRCLIB).
- Téléchargement hors ligne chiffré (conteneur `.seao` v2, déchiffrement en mémoire).
- Listen Together : salons chiffrés de bout en bout, codes `XXXX-XXXXX`, relais `wss://together.seaow.com`.
- Seaow Connect : appairage d’appareils (code à 6 caractères ou QR), un appareil actif, commandes à distance, via `api.seaow.com`.
- Last.fm (scrobbling) et Discord Rich Presence sur desktop.
- Mises à jour signées (Minisign + SHA-256), canaux Production / Beta / Nightly.
- Interface bilingue français / anglais, thèmes Espresso Dark et Crema Light.

Ce que le produit **ne** fait **pas** : il ne stocke pas de fichiers musicaux côté serveur, il n’a pas de compte Seaow, et il ne parle ni à Spotify ni à l’API YouTube officielle.

## 3. Carte des composants

```text
Clients
  apps/flutter/          Client de production déclaré (Flutter 3.50, Material 3)
  apps/desktop/native/   Client desktop Rust (iced) encore présent et testé
  apps/desktop/shell/    Coque Tauri 2 historique
  apps/desktop/web/      Interface Svelte 5 de la coque Tauri (toujours testée)
  apps/android/          Client Kotlin / Compose historique, aligné en version

Cœur
  core/  (crate seaowcore)
    ytm/ + catalog/      Client InnerTube YouTube Music
    resolver/            Résolution de flux + solveur JS des challenges YouTube
    auth/                Session Google
    offline/             Coffre .seao
    connect/             Connect + Listen Together
    taste/               Recommandations locales
    desktop/             libmpv, auth navigateur, MPRIS/SMTC, mises à jour
    ffi/                 Pont C-ABI + UniFFI vers Flutter et Kotlin

Services (Node.js 22)
  services/web/          Vitrine seaow.com et pages de music.seaow.com
  services/updates/      Manifestes et binaires de mise à jour
  services/together/     Relais WebSocket Listen Together
  services/api/          Seaow Connect (HTTP + WebSocket + SQLite)
  services/stack/        Compose + Caddy prévus pour une VM GCP nommée « seaow »
```

### Stack

| Couche | Technologie sur `main` |
| --- | --- |
| Cœur | Rust, édition 2021, crate `seaowcore` 2.4.10 |
| Lecture desktop | `libmpv` chargé dynamiquement |
| Client déclaré production | Flutter 3.50, Dart, `2.4.10+2041000` |
| Clients historiques encore dans l’arbre | Tauri 2 + Svelte 5 ; iced 0.13 ; Kotlin / Media3 |
| Services | Node.js 22, `ws`, SQLite intégré (`node:sqlite`) pour l’API |
| Reverse proxy documenté | Caddy 2, TLS Let’s Encrypt, réseau hôte |
| CI GitHub | Deux workflows manuels : build Flutter Windows, miroir de release. Aucune CI de tests sur push ou pull request |
| Licence | PolyForm Noncommercial 1.0.0 |

Trois interfaces desktop coexistent : Flutter (annoncé comme production dans `AGENTS.md`), iced natif, et Tauri/Svelte. Les trois sont encore versionnées 2.4.10. Le README racine décrit toujours Tauri, Svelte et Kotlin, pas Flutter.

## 4. Ce qui fonctionne

Vérifications lancées le 1er janvier 2027 sur cette machine, après installation de Rust 1.101 et des bibliothèques GTK/WebKit nécessaires à la coque Tauri sous Linux.

| Suite | Résultat |
| --- | --- |
| `cargo test --workspace` | OK. Tauri 246 réussis (4 ignorés), `seaowcore` 206 réussis, desktop natif 72 réussis |
| `cargo clippy --workspace --all-targets -- -D warnings` | OK, 0 warning |
| `node --test` services `api`, `together`, `updates`, `web` | OK (2 + 1 + 17 + 3) |
| `pnpm --dir apps/desktop/web check` | 0 erreur, 0 warning |
| `pnpm --dir apps/desktop/web test` | 293 réussis |
| `node --test tools/android/tests/*.test.cjs` | 355 réussis, 4 ignorés (scénarios PowerShell) |
| Tests d’empaquetage desktop | 10 réussis, 2 en échec faute de `makensis` sur cette machine |

Les services backend sont petits, lisibles, et couverts par des tests d’intégration locaux. Listen Together chiffre côté client ; le relais ne voit que des trames opaques. L’API Connect hache les jetons, limite le débit, et persiste l’appairage dans SQLite.

Les clients envoient déjà l’en-tête `Origin: https://tauri.localhost` vers le relais Together, ce qui correspond à la liste d’origines du serveur. Ce n’est pas un bug actuel ; c’est un héritage Tauri à conserver tant que les clients natifs s’en servent.

## 5. Ce qui est à moitié fait

- **Documentation en retard.** `AGENTS.md` et `docs/architecture.md` décrivent 2.4.0. Le code et les releases sont en 2.4.10. Le README ignore Flutter.
- **Trois clients desktop.** Flutter est désigné comme production, mais iced et Tauri restent dans l’espace de travail Cargo et dans les tests. On ne peut pas dire, depuis le dépôt seul, lequel est réellement installé chez les utilisateurs.
- **Services encore pensés pour Cloudflare Workers puis pour une VM GCP.** `services/updates/handler.mjs` parle encore de bucket R2 / `UPDATES_BUCKET`. `services/updates/server.mjs` et `services/stack/README.md` parlent de la VM GCP `seaow` et de `/opt/seaow`. Les scripts de déploiement (`tools/shared/deploy_server.ps1`, `tools/android/deploy_android.mjs`) poussent en SSH/SCP vers `/opt/seaow/updates`.
- **Noms CDN ambigus.** Les outils de publication utilisent encore le vocabulaire « R2 key » alors que la cible actuelle documentée est un disque local servi par `services/updates`. La cible demandée maintenant est CloudFront + S3 `eu-west-3` pour `cdn.seaow.com`.
- **Pocket ID absent.** Aucune occurrence d’OIDC, de Pocket ID ou de `id.seaow.com` dans le dépôt. Les connexions actuelles sont Google (YouTube Music) et Last.fm. Les jetons Connect sont des secrets d’appareil, pas des comptes humains.
- **Together sans base.** Les salons vivent en mémoire (`RoomManager`, 8 membres max, 5 000 salons). Un redémarrage vide les salons. C’est acceptable pour un relais, à documenter comme tel.
- **Pas de `.dockerignore`.** Les Dockerfiles copient le contexte du service ; un `node_modules` local peut entrer dans l’image.
- **`services/api` épingle `ws@8.23.3`.** `npm audit --omit=dev` signale deux avis de déni de service sur `ws` 8.0.0–8.23.3 (correctif disponible). `services/together` résout `ws@8.23.4` et l’audit de production est propre. À traiter avant une remise en ligne publique.
- **Images Docker incomplètes pour Dokploy.** Pas de `HEALTHCHECK` dans les Dockerfiles (les sondes sont seulement dans `compose.yaml`). `services/together` lance `npm install` sans lockfile reproductible. Les Dockerfiles n’utilisent pas `npm ci`.
- **Origines CORS / WebSocket figées.** L’API autorise `seaow.com`, `music.seaow.com`, `cdn.seaow.com`, `api.seaow.com` et les origines Tauri. Together n’autorise que les origines Tauri. Un futur client web sur `music.seaow.com` ne pourrait pas ouvrir Together sans changement.

## 6. Ce qui est cassé ou non vérifiable ici

- **Flutter.** Le SDK Flutter n’est pas installé sur cette machine. `flutter analyze` et `flutter test` n’ont pas été lancés. Le client annoncé comme production n’a donc pas été revalidé dans cet audit.
- **Tests Kotlin Android.** `apps/android/tests/run_native_tests.sh` s’arrête : `kotlinc` est absent. Java 21 est présent.
- **Empaquetage Windows.** Deux tests NSIS échouent ici uniquement parce que `makensis` n’est pas dans le `PATH`. Ce n’est pas une preuve que les installeurs sont cassés.
- **Cross-compilation Windows** (`cargo xwin`) non lancée : l’outil n’est pas installé.
- **Lecture réelle YouTube Music** non exercée : pas de compte, et ce n’est pas nécessaire pour l’audit de structure. Les tests unitaires du solveur et des parseurs passent ; ils ne prouvent pas que YouTube accepte encore les clients `WEB_REMIX` / `ANDROID_VR` en janvier 2027.
- **Points d’entrée publics.** Depuis cet environnement, le 1er janvier 2027 :
  - `https://id.seaow.com/` répond HTTP 200, certificat Let’s Encrypt, Pocket ID derrière Caddy.
  - `api.seaow.com`, `together.seaow.com`, `music.seaow.com`, `cdn.seaow.com` et `seaow.com` acceptent la connexion TCP sur 443, puis la poignée de main TLS se coupe sans certificat. Le port 80 renvoie une réponse vide.
  - Conclusion prudente : l’identité `id.seaow.com` est joignable ; les hôtes Music documentés ne servent plus de HTTPS valide depuis ce point d’observation. Iris devra confirmer depuis le lab, car un filtrage local ne peut pas être exclu à 100 %. Le dépôt, lui, suppose toujours une VM GCP et des chemins `/opt/seaow`.

## 7. Travail `2.5.0-nightly`

`origin/nightly` n’est pas fusionné dans `main`. `origin/beta` pointe sur le même commit que `main`.

Commits propres à `nightly` (après les merges de `main`) :

- `b8b65fe` moteur audio desktop Rust Symphonia + Opus + CPAL, en remplacement de `libmpv`
- `f17d20d` client Android Compose aligné
- `dffc733` desktop natif retravaillé, cache pochettes 12 Mio
- `9316caf` documentation du moteur sans `libmpv`
- `d6c4249` version `2.5.0-nightly.1`
- `c2633bc` passage de Penpot à Figma comme source de design
- `5837334` renommage du crate `seaowcore` en `engine`
- `29c2767` interface desktop « Mizu », connexion bidirectionnelle, `2.5.0-nightly.2`

Faits utiles :

- `apps/desktop/native` est en `2.5.0-nightly.2`. `apps/android/version.json` est encore en `2.5.0-nightly.1`.
- Un crate `ui/` apparaît (rendu 2D maison, backends Linux Cairo/Pango et Windows Direct2D). Environ 254 fichiers touchés, +36 000 / −28 000 lignes par rapport à `main`.
- Le catalogue reste InnerTube / YouTube Music. `nightly` ne commence pas l’intégration Spotify ni l’API YouTube officielle.
- `services/` est identique à `main` : le chantier nightly est client, pas hébergement.
- `docs/architecture.md` sur `nightly` mélange encore le récit Flutter 2.4.0 avec le crate `engine` et les clients natifs. La spec desktop nightly (`docs/native_desktop.md`) décrit iced, alors que le dernier commit parle de Mizu. La documentation nightly est elle aussi en retard sur son propre code.
- Les tests de `nightly` n’ont pas été relancés dans cet audit (autre arbre, autre crate). L’état « ça compile » de nightly reste à confirmer avant toute fusion.

`nightly` est un laboratoire de client natif. Ce n’est pas une base pour le pivot streaming, et ce n’est pas ce qu’il faut déployer sur Dokploy.

## 8. Dépendances à une infrastructure disparue ou déplacée

| Dépendance dans le dépôt | État constaté | Conséquence |
| --- | --- | --- |
| VM GCP `seaow`, `/opt/seaow/{stack,updates,apidata,caddydata}` | Plus la cible d’hébergement. Les scripts et README la citent encore | Un déploiement « tel quel » viserait une machine qui n’est plus le contrat |
| Caddy en `network_mode: host`, ports 80/443 | Dokploy termine déjà TLS et route les domaines | Le service `seaowcaddy` ne doit pas être redéployé tel quel sur `vm-apps-01` |
| `cdn.seaow.com` servi par `services/updates` | La cible demandée est CloudFront + S3 `eu-west-3` | Le conteneur updates ne doit plus être l’origine publique du CDN |
| Publication SSH/SCP et vocabulaire R2 | Scripts liés à l’ancienne origine | La chaîne de release (signature locale, manifeste, HTTPS) est à recaler sur S3 |
| `seaowsign`, Outline, Penpot | Hors dépôt ; `nightly` a déjà basculé le design vers Figma | Rien de tout cela n’est requis pour faire tourner API et Together |
| `music.seaow.com`, `api.seaow.com`, `together.seaow.com` | HTTPS non établi depuis cet audit | Connect, Together et les mises à jour clients sont indisponibles tant que ces noms ne répondent pas |
| `id.seaow.com` | Joignable | Pocket ID peut servir plus tard ; le code Music ne l’utilise pas encore |

Les clients pinnent `wss://together.seaow.com`, `https://api.seaow.com` et les manifestes `cdn.seaow.com` / `music.seaow.com`. Tant que ces noms ne sont pas rétablis, Listen Together, Connect et les mises à jour automatiques ne peuvent pas fonctionner en production, même si le code local est sain.

## 9. Adéquation au déploiement Dokploy (constat, sans implémentation)

Cible : Dokploy sur `vm-apps-01`, Docker, un conteneur de base par application, noms publics `api.seaow.com`, `music.seaow.com`, `together.seaow.com`, fichiers statiques sur `cdn.seaow.com` (CloudFront + S3 `eu-west-3`), connexions humaines via Pocket ID (`id.seaow.com`) là où c’est pertinent.

### Ce qui peut être repris

- Les quatre services ont déjà un Dockerfile Node 22, un utilisateur non root, et une route `/health`.
- `services/api` a besoin d’un volume inscriptible pour SQLite (`SQLITE_PATH`, aujourd’hui `/data/connect.sqlite3`).
- `services/together` est sans état disque.
- Les sondes Compose actuelles appellent `GET /health` en HTTP local. Dokploy sait lire un `healthcheck` Compose.

### Ce que le dépôt devra changer avant un déploiement propre

Rien de ceci n’est fait dans cette pull request. C’est la liste de travail pour Iris et pour la suite.

1. **Sortir Caddy du Compose applicatif.** Dokploy publie les domaines. Le Compose à déployer ne doit contenir que les services Music, sur le réseau Docker de Dokploy, sans `network_mode: host` et sans bind `127.0.0.1:810x`.
2. **Un Compose (ou une application Dokploy) par service public**, pour coller à « un conteneur de base par application » :
   - `api` : conteneur Node + volume nommé Docker pour SQLite. SQLite n’est pas un second conteneur ; si la règle du lab impose un moteur séparé, il faudra migrer Connect vers Postgres dans ce conteneur dédié. Aujourd’hui le code ne parle que SQLite.
   - `together` : conteneur Node, pas de base. Les salons restent en mémoire ; une seule réplique.
   - `web` : conteneur Node pour `music.seaow.com` (vitrine, téléchargement, confidentialité).
   - `updates` : à ne garder que si `music.seaow.com/updates` reste une origine. Les octets publics de `cdn.seaow.com` doivent partir vers S3, pas vers ce conteneur.
3. **Variables d’environnement**, injectées par Dokploy (fichier `.env` du Compose, référencé explicitement ; Dokploy n’injecte pas tout seul les variables dans les conteneurs) :
   - Commun : `NODE_ENV=production`, `PORT`, `HOST=0.0.0.0`.
   - API : `SQLITE_PATH` (ou plus tard `DATABASE_URL`), origines autorisées si elles deviennent configurables.
   - Together : `ALLOW_DEV_ORIGIN=false`, et plus tard la liste d’origines si un client web apparaît.
   - Updates, s’il reste : `UPDATES_DIR`, `WEB_UPSTREAM`.
   - Aucun secret dans Git. Les futurs secrets Spotify / Google iront dans l’onglet Environment de Dokploy.
4. **Santé.** Ajouter un `HEALTHCHECK` dans chaque Dockerfile, en plus du Compose. Pour l’API, `/health` doit échouer si SQLite n’est pas ouvrable. Pour Together, `/health` suffit. Dokploy redémarre un conteneur malsain ; la sonde doit donc tester le service, pas seulement le processus.
5. **WebSocket.** `api.seaow.com` et `together.seaow.com` doivent autoriser l’upgrade WebSocket, avec des délais de lecture longs. C’était le rôle du Caddy actuel (`read_timeout 0`). À vérifier dans la config de domaine Dokploy.
6. **Proxy et IP client.** Les limiteurs lisent `X-Forwarded-For` seulement si l’adresse source est privée ou loopback. Derrière le proxy Dokploy, c’est le bon modèle, à condition que le proxy envoie bien cet en-tête.
7. **Volumes.** Dokploy recommande des volumes nommés, pas des chemins hôte absolus (`/opt/seaow/...` serait effacé ou hors contrat). Le volume API doit survivre aux redéploiements. Activer les sauvegardes de volume Dokploy sur ce volume.
8. **`cdn.seaow.com`.** Publier les artefacts signés vers S3 `eu-west-3`, invalider CloudFront, et garder les manifestes en `no-store`. Les clients qui téléchargent depuis `cdn.seaow.com` n’ont pas besoin que le lab serve ces fichiers.
9. **`music.seaow.com`.** Peut rester la vitrine et la page de téléchargement, en pointant les boutons vers le CDN. Ce n’est pas un lecteur web aujourd’hui.
10. **Pocket ID.** Utile le jour où Seaow aura des comptes humains (salons nommés, liste d’appareils liée à une personne). Inutile pour le simple reverse proxy. Ne pas le brancher sur la connexion YouTube Music actuelle : ce sont deux identités différentes. Spotify et Google garderont leur propre OAuth.
11. **Images.** `npm ci`, lockfile commité, `.dockerignore`, utilisateur `node`, système de fichiers en lecture seule sauf le volume de données, limites mémoire déjà présentes dans l’ancien Compose (128–512 Mio) à reporter.
12. **Correctif `ws` sur l’API** avant exposition publique.

### Ordre de remise en ligne suggéré

D’abord `together` et `api`, parce que les clients déjà installés les appellent par nom. Ensuite la vitrine `music.seaow.com`. Le CDN S3/CloudFront peut avancer en parallèle, car il ne dépend pas de ces conteneurs. Caddy de l’ancien stack reste hors de ce déploiement.

## 10. Risque produit principal

Le cœur qui fait la valeur actuelle — catalogue YouTube Music, résolution de flux, lecture hors ligne, paroles — repose sur InnerTube, une interface non documentée, et sur l’extraction de flux. Les conditions YouTube interdisent l’accès automatisé non autorisé, les API non documentées, le téléchargement et la lecture hors ligne sans accord écrit. Ce n’est pas un détail d’implémentation : c’est le socle du produit 2.4.10.

La suite recommandée est dans [architecture-streaming.md](./architecture-streaming.md). En bref : pivoter vers une couche sociale branchée sur le compte de chaque auditeur, prototyper Spotify dans les limites du palier Personal, et traiter YouTube officiel comme un lecteur vidéo visible, pas comme un remplaçant de YouTube Music.

## 11. Sources de cet audit

- Arbre `main` et `nightly` du dépôt, documentation interne, Dockerfiles, Compose, Caddyfile.
- Commandes de test listées en section 4.
- Sondes HTTPS/HTTP du 1er janvier 2027 vers les noms `*.seaow.com`.
- GitHub Releases et workflows du dépôt `aurelienclosson/Music`.
