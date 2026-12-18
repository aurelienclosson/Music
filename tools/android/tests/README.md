# Régressions Mobile — Seaow Music V1 (`1.0.0`)

Depuis la racine du dépôt, avec les dépendances de `apps/desktop/web` installées :

```bash
node --test tools/android/tests/*.test.cjs
pnpm --dir apps/desktop/web check
pnpm --dir apps/desktop/web test
cargo test --workspace
bash apps/android/tests/run_native_tests.sh
```

## Couverture des suites Node (`tools/android/tests/`)

- `audio.test.cjs` : moteur WebAudio TypeScript avec éléments média simulés (reprise, remplacement de lecture, pause, erreurs, annulation et reprise de fondu enchaîné).
- `offline.test.cjs` : store hors-ligne TypeScript avec pont IPC simulé (erreurs, progression, chargement initial, collections partielles, suivi automatique et purge).
- `updater.test.cjs` : vérifications du manifeste OTA (`music.seaow.com`), rappels, installations différées, état géré par magasin autorisé (`store_managed_update`) et diagnostics natifs.
- `update_guidance.test.cjs` : présentation honnête des refus Android, erreurs d'intégrité/stockage/réseau, guidage Galaxy Store / Google Play et absence d'affirmation invérifiable sur les protections système.
- `diagnostics.test.cjs` : conservation des diagnostics d'installation Android avec masquage des URL, identifiants, chemins privés et secrets.
- `ui.test.cjs` : compilation des composants Svelte mobiles et validation des gestes tactiles, du Retour Android et des verrous d'écran.
- `player_ui.test.cjs` : curseurs tactiles mobiles, suppressions rapprochées de la file, paroles synchronisées et contrôles vidéo.
- `settings_ui.test.cjs` : menus dans le viewport visible avec clavier, focus des dialogues, suggestions isolées par compte/langue et gestion des téléchargements.
- `collections.test.cjs` : téléchargements complets malgré les filtres, menus de collection/artiste et pagination Android.
- `secondary_ui.test.cjs` : Retour Android des panneaux, invitations Listen Together épinglées sur `wss://together.seaow.com` (refus des relais tiers), doubles validations et reprise après connexion.
- `security_config.test.cjs` : durcissement CSP strict, isolation du solveur JS dans `solver.worker.ts`, validation d'origine `@JavascriptInterface`, chemins `Seaow/Music`, séparation des variantes `store` et `direct`, et absence de secrets en dur.
- `release_classifier.test.cjs` : classifieur automatique de livraison Android (`tools/android/classify_android_release.mjs`) distinguant `ui-only` (pack OTA UI signé Minisign sans réinstallation APK) et `native-required` (nouvelle version APK/AAB via magasin autorisé).
- `build.test.cjs` & `deploy.test.cjs` : scénarios PowerShell de build (`-Distribution store|direct`) et de déploiement (`seaowupdates`) exécutés sous Windows (ignorés automatiquement sur Linux).

## Tests natifs Kotlin JVM (`apps/android/tests/`)

```bash
bash apps/android/tests/run_native_tests.sh
```

Sur Windows (avec vérification optionnelle contre le SDK Android 36) :

```powershell
powershell -ExecutionPolicy Bypass -File apps/android/tests/run_native_tests.ps1 -CheckAndroidApi
```

Le lanceur exécute **38 tests unitaires JVM Kotlin** couvrant :
- `AndroidUpdatePolicyTest` : décisions `PackageInstaller`, versions, signataires, délais, annulations et récupération.
- `AndroidSecurityPolicyTest` : validation stricte d'origine des WebViews, navigation Google/YouTube et règles de nettoyage.
- `AndroidArtworkPolicyTest` : hôtes et tailles autorisés pour les pochettes.
- `AndroidStoragePathsTest` : hiérarchie Scoped Storage `Seaow/Seaow Music/...` (données, cache, mises à jour UI/APK, hors-ligne, partages `FileProvider`).
- `AndroidDistributionPolicyTest` : détection dynamique de la source d'installation (`getInstallSourceInfo`), identification Galaxy Store / Google Play, refus du sideload sur les installations gérées par store et sélection de la fiche magasin.

## Commandes de build Android

Variante directe signée (par défaut, Google Play et Samsung Galaxy Store refusant les clients YouTube Music directs) :

```bash
bash tools/android/build_android.sh --distribution direct --apk-only --no-deploy
```

Variante opt-in sans permissions de sideload (`store`) :

```bash
bash tools/android/build_android.sh --distribution store --apk-only --no-deploy
```

Livraison OTA d'interface uniquement (sans réinstallation APK) :

```bash
node tools/android/classify_android_release.mjs --base <ref> --head HEAD
node tools/android/build_ui_bundle.mjs --ui-version 1.0.0-ui.1
node tools/android/deploy_ui_bundle.mjs --channel android
```

Les builds Desktop et Android partagent le frontend et doivent être exécutés séquentiellement. Ces tests automatisés ne remplacent pas une recette finale sur appareil Android physique.
