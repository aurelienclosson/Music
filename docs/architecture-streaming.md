# Architecture streaming — Seaow Music comme couche sociale

Proposition du 1er janvier 2027. Documentation uniquement. Elle s’appuie sur l’état des lieux ([etat-des-lieux.md](./etat-des-lieux.md)) et sur les sources publiques Spotify et YouTube consultées le même jour.

Objectif d’Aurélien : Seaow Music se branche sur les services que les gens utilisent déjà, au lieu d’héberger un catalogue. Listen Together, les salons, les files et la synchronisation restent la valeur propre de Seaow.

## 1. Recommandation

**Oui, le projet doit pivoter.**

Le lecteur actuel est un client YouTube Music non officiel. Il ne peut pas devenir un produit durable, même auto-hébergé et non commercial. Les API officielles ne permettent pas de reconstruire ce lecteur : YouTube Music n’a pas d’API publique, et le lecteur YouTube intégrable est un lecteur vidéo visible, avec publicités, sans extraction audio et sans hors-ligne.

Ce qui reste réaliste :

1. **Prototyper tout de suite sur Spotify, palier Personal.** Aurélien doit avoir Spotify Premium. Le propriétaire plus 5 comptes autorisés peuvent utiliser l’application, usage non commercial. Chaque auditeur qui lance ou contrôle la lecture doit être Premium.
2. **Faire de Seaow une couche sociale**, pas un second Spotify ni un second YouTube Music. Chaque personne lit sur **son** compte, **son** appareil. Seaow synchronise le salon, la file et les commandes. Seaow ne relaie jamais l’audio.
3. **Traiter YouTube officiel à part.** Data API pour chercher des vidéos et lire des playlists YouTube. Lecteur IFrame visible pour lire. Pas de bibliothèque YouTube Music, pas de ytmusicapi, pas d’InnerTube dans le produit pivoté.
4. **Ne pas mélanger Spotify et un autre flux dans la même expérience de lecture.** La politique développeur Spotify interdit d’intégrer des flux ou des contenus d’un autre service, paroles comprises, et interdit le webcast d’une source vers plusieurs auditeurs.
5. **Le palier Business Spotify** (entreprise enregistrée, vérification KYB, accord de Spotify) est le passage obligé dès que l’application doit servir des gens hors de ce cercle de 6. Ce n’est pas le premier jalon.

Le prototype Personal suffit pour valider Listen Together dans le foyer et le cercle proche. Il ne suffit pas pour une application publique `music.seaow.com`.

Les nouvelles conditions Spotify s’appliquent aux développeurs existants à partir du **7 janvier 2027**. Toute intégration Spotify doit naître déjà conforme.

## 2. Spotify — ce qui est réellement possible

Sources : [paliers d’accès](https://developer.spotify.com/personal/documentation/web-api/concepts/access-tiers), [annonce du 8 décembre 2026](https://developer.spotify.com/blog/2026-12-08-updates-to-spotify-for-developers), [changelog de décembre 2026](https://developer.spotify.com/personal/documentation/web-api/references/changes/december-2026), [gestion des utilisateurs](https://developer.spotify.com/personal/documentation/web-api/concepts/user-management), [référence Personal](https://developer.spotify.com/personal/documentation/web-api/reference), [Web Playback SDK](https://developer.spotify.com/documentation/web-playback-sdk), [politique développeur en vigueur](https://developer.spotify.com/policy), [Soloist](https://developer.spotify.com/personal/documentation/soloist).

### 2.1 Paliers

| | Personal | Business |
| --- | --- | --- |
| Pour qui | Projet personnel, apprentissage, usage non commercial | Produit proposé à des utilisateurs, porté par une entreprise |
| Qui peut s’en servir | Le propriétaire et jusqu’à 5 autres comptes ajoutés dans User Management | Tous les comptes Spotify, après accord |
| Condition | Le propriétaire de l’app doit avoir Premium | Entreprise enregistrée, vérification KYB, approbation de l’intégration |
| Quotas | Quotas de compte, partagés entre les apps Personal, plus limites de débit | Limites de débit, dont certaines par endpoint |
| Nom précédent | Development Mode (renommé en décembre 2026) | Extended Quota Access |

Un compte absent de la liste d’autorisation peut terminer OAuth, puis reçoit `403` à l’appel API. Retirer quelqu’un de la liste peut prendre jusqu’à quelques heures. L’e-mail saisi doit être exactement celui du compte Spotify.

Le billet de février 2026 limitait encore à **une** Client ID par développeur. La documentation Apps actuelle autorise jusqu’à 25 apps par compte développeur. Pour Seaow, une seule app Personal suffit au prototype.

### 2.2 Lecture et Premium

- Les commandes de lecture (`/me/player/play`, pause, seek, suivant, file, transfert) exigent **Premium pour l’utilisateur** dont on contrôle le compte. Un compte gratuit reçoit `PREMIUM_REQUIRED`.
- Le tutoriel officiel de contrôle de lecture indique aussi que **le propriétaire de l’app doit avoir Premium** pour les requêtes.
- Le **Web Playback SDK** lit dans le navigateur. Il exige Premium, hors offres uniquement mobiles (Lite, Premium Mini). Il crée un appareil Spotify Connect local. Sur iOS, la lecture ne démarre pas toute seule après un transfert : l’utilisateur doit interagir.
- Les scopes utiles : `user-read-playback-state`, `user-modify-playback-state`, `streaming` pour le SDK, plus `user-read-private` et `user-read-email` pour reconnaître le compte.
- La recherche Personal est plafonnée (au plus 10 résultats par appel, 5 par défaut). Les endpoints de popularité, de nouveautés et de titres les plus écoutés d’un artiste restent absents du palier Personal. Décembre 2026 a rétabli les lectures par lot (`GET /tracks`, `/albums`, `/artists`, etc.).

La référence Personal actuelle couvre albums, artistes, bibliothèque, lecteur, playlists, recherche, titres et profil. C’est assez pour un salon : chercher, afficher, mettre en file, lire, synchroniser.

### 2.3 Ce que la politique interdit, et qui touche Seaow

Points directement applicables, politique développeur Spotify :

- Pas de webcast : une application ne peut pas jouer un contenu d’une seule source vers plusieurs auditeurs simultanés. **Listen Together doit faire lire chaque compte Premium sur son propre appareil.**
- Pas d’intégration avec les flux ou contenus d’un autre service, **y compris les paroles**.
- Pas de mix, fondu ou superposition de contenus Spotify avec un autre audio, y compris un autre contenu Spotify. Le fondu enchaîné actuel du lecteur Seaow ne peut pas s’appliquer tel quel à Spotify.
- Pas de produit qui imite ou remplace l’expérience cœur de Spotify sans accord écrit. Seaow doit apporter une valeur distincte : le salon, la présence, la file partagée.
- Métadonnées et pochettes seulement avec attribution Spotify et lien vers le service. Pas de lecture sans pochette, métadonnées et attribution.
- Usage commercial d’une app de streaming interdit hors cadre autorisé. La licence PolyForm Noncommercial du dépôt va dans le même sens, mais elle ne remplace pas l’accord Spotify.
- Le Web Playback SDK ne s’utilise pas dans un projet commercial sans accord écrit préalable.
- Données utilisateur : politique de confidentialité, déconnexion, suppression sous 5 jours.

### 2.4 Spotify Soloist

Soloist est un client Spotify sans interface, pour usage personnel, Linux / Mac Apple Silicon / Windows x86_64. Chaque utilisateur génère sa propre clé. Les builds expirent au bout de 90 jours. L’API WebSocket locale n’a ni TLS ni contrôle d’origine : elle ne doit écouter que sur la machine.

Soloist peut aider un prototype desktop personnel. Il ne remplace pas le Web Playback SDK pour Android, et il ne se redistribue pas dans l’installeur Seaow.

### 2.5 Dans le palier Personal, concrètement

Possible pour Aurélien et 5 comptes autorisés, tous Premium pour la lecture :

- Connexion OAuth de chaque personne à **son** compte Spotify.
- Recherche, lecture de playlists et de la bibliothèque de cette personne.
- Lecture dans un client Seaow via Web Playback SDK (web / WebView) ou contrôle de l’appareil Spotify déjà ouvert (téléphone, enceinte) via l’API Player.
- Salon Seaow : l’hôte choisit un titre Spotify ; chaque membre Premium lance **le même URI** sur son propre appareil ; pause, seek et passage au titre suivant sont des commandes envoyées à chaque compte, pas un flux audio partagé.
- File de salon côté Seaow, avec correspondance vers des URI Spotify.

Impossible ou hors cadre en Personal :

- Ouvrir l’app à n’importe quel visiteur.
- Faire écouter un compte gratuit via l’API de lecture ou le SDK.
- Un salon mixte où un membre lit Spotify et un autre lit YouTube dans la même session synchronisée, si l’app est une intégration Spotify.
- Paroles tierces (LRCLIB ou YouTube) affichées dans l’expérience Spotify.
- Compter sur Personal pour `music.seaow.com` public.

Le palier Business devient nécessaire pour : plus de 5 invités, une app proposée au public, et une intégration revue par Spotify. Il faut une entreprise enregistrée. Seaow, projet personnel d’Aurélien, n’est pas aujourd’hui ce dossier. Tant que ce dossier n’existe pas, le produit public Spotify reste fermé.

## 3. YouTube Music, YouTube Data API, lecteur IFrame

Sources : [API YouTube](https://developers.google.com/youtube/apis), [Data API](https://developers.google.com/youtube/v3/getting-started), [politiques développeur](https://developers.google.com/youtube/terms/developer-policies) (mise à jour 6 novembre 2026), [fonctionnalités minimales](https://developers.google.com/youtube/terms/required-minimum-functionality) (3 décembre 2026), [lecteur IFrame](https://developers.google.com/youtube/iframe_api_reference), [conditions YouTube](https://www.youtube.com/t/terms).

### 3.1 Pas d’API YouTube Music

Google ne publie pas d’API YouTube Music. La demande publique d’une API de bibliothèque et de lecture (Issue Tracker, décembre 2026) a été classée hors du canal YouTube API. Il n’y a pas de programme développeur YouTube Music auquel postuler.

Les bibliothèques non officielles (`ytmusicapi` et équivalents) parlent à InnerTube. Les conditions YouTube interdisent l’accès automatisé non autorisé. Les politiques des API YouTube interdisent les API non documentées et le scraping. **Ces bibliothèques ne sont pas une option légale pour le produit pivoté.** Le client InnerTube actuel est dans la même situation.

### 3.2 Ce que la Data API v3 autorise

Avec une clé de projet Google, ou OAuth pour le compte de l’utilisateur :

- rechercher des vidéos, chaînes et playlists publiques ;
- lire les métadonnées d’une vidéo ;
- avec OAuth, lister et modifier les playlists YouTube de la personne.

Quota par défaut : 100 appels `search.list` par jour, 100 `videos.insert`, et 10 000 unités par jour pour le reste. Une recherche coûte cher dans ce budget. Un salon de 6 personnes peut tenir ; un catalogue musical interactif non.

La Data API **ne fournit pas** : la bibliothèque YouTube Music, les titres likés Music, les albums et artistes au sens Music, l’historique Music, ni aucun flux audio. « Watch later » n’est pas lisible. Les données API stockées doivent être rafraîchies ou supprimées dans les délais des politiques (ordre de 30 jours pour les données non autorisées à être conservées plus longtemps).

Les playlists YouTube Music sont souvent des playlists YouTube. Ce recouvrement ne donne pas le droit de traiter YouTube Music comme un catalogue musical ouvrable.

### 3.3 Ce que le lecteur IFrame autorise

Le lecteur IFrame est la voie officielle pour lire une vidéo YouTube dans une page ou une WebView :

- lecture, pause, seek, file, volume, événements d’état ;
- pas d’OAuth obligatoire pour lire une vidéo publique intégrable ;
- le lecteur doit rester **visible**, au moins 200×200 px, sans overlay sur le lecteur ni sur ses contrôles ;
- interdiction de lire depuis un lecteur en arrière-plan, donc pas de lecture écran éteint façon application musicale ;
- interdiction de séparer la piste audio de la vidéo ;
- interdiction de télécharger, mettre en cache ou proposer le hors-ligne sans accord écrit ;
- interdiction de retirer ou bloquer les publicités ;
- interdiction de modifier le lecteur hors paramètres documentés ;
- l’en-tête `Referer` doit identifier l’application, y compris en WebView ;
- certaines vidéos refusent l’intégration (erreur 101 / 150) ;
- l’autoplay scripté n’est permis que si le lecteur est visible à plus de moitié, et un seul lecteur peut démarrer tout seul à la fois.

Un client API ne doit pas se substituer à YouTube ni recréer l’expérience de navigation YouTube sans valeur indépendante forte. Un « YouTube Music Seaow » construit sur l’IFrame resterait un lecteur vidéo YouTube, pas le produit actuel.

### 3.4 Conséquence pour Seaow

YouTube officiel peut servir à :

- chercher une vidéo et l’ajouter à une file de salon **YouTube** ;
- lire cette vidéo dans un lecteur visible, synchronisé en commandes (lecture, pause, seek) entre membres ;
- importer ou lire des playlists YouTube de l’utilisateur connecté.

YouTube officiel ne peut pas servir à :

- remplacer le lecteur audio actuel ;
- garder le hors-ligne, l’égaliseur sur le flux, le fondu, la lecture en arrière-plan ;
- lire la bibliothèque YouTube Music.

## 4. Architecture cible

Seaow devient le lieu du salon. Spotify ou YouTube restent le lieu du son.

```text
Téléphone / desktop de chaque membre
  Client Seaow
    compte Seaow          -> Pocket ID (id.seaow.com), plus tard
    compte Spotify        -> OAuth Spotify, jetons sur l’appareil ou coffre serveur
    lecteur               -> appareil Spotify de CETTE personne
                             (SDK, ou app Spotify déjà ouverte)
    salon                 -> wss://together.seaow.com

together.seaow.com
  relaie des commandes de salon
  ne reçoit jamais d’audio
  ne détient pas les jetons Spotify

api.seaow.com
  présence, appareils, éventuellement comptes Seaow
  pas de catalogue musical

Spotify / YouTube
  catalogue, droits, lecture, publicités YouTube
```

### 4.1 Règle de lecture

Dans un salon, le son sort toujours de l’abonnement de la personne qui écoute.

- Spotify : chaque membre Premium a son propre appareil actif. Le serveur de salon envoie « titre `spotify:track:…`, position 1:12, en lecture ». Le client de chaque membre applique cette consigne à **son** lecteur.
- YouTube : chaque membre a son lecteur IFrame visible. La même consigne s’applique à ce lecteur. La synchronisation sera moins serrée (publicités, refus d’intégration, autoplay).
- Un salon a **un** fournisseur. On ne convertit pas un titre Spotify en vidéo YouTube à l’intérieur d’une session Spotify.

Cette règle respecte l’interdiction de webcast et garde Seaow hors du chemin des droits audio.

### 4.2 Abstraction commune

Un petit contrat interne, indépendant du fournisseur :

| Opération | Rôle |
| --- | --- |
| `connect(user)` | Lier le compte du fournisseur |
| `search(query)` | Résultats affichables, avec attribution |
| `resolve(shareId)` | Passer d’un lien ou d’un code salon à un identifiant fournisseur |
| `playback.play / pause / seek` | Agir sur l’appareil **local** de l’utilisateur |
| `playback.state` | Position, durée, titre, pochette |
| `queue` locale | File du lecteur de cette personne |
| `capabilities` | Ce que ce fournisseur sait faire (seek précis, arrière-plan, hors-ligne) |

Deux adaptateurs seulement au début :

- `SpotifyAdapter` : Web API + Web Playback SDK, ou contrôle de l’appareil Spotify Connect de l’utilisateur.
- `YouTubeAdapter` : Data API pour la recherche et les playlists, IFrame pour la lecture.

Le salon Seaow ne manipule que des `shareId` opaques (`spotify:track:…` ou identifiant vidéo YouTube) plus l’état de transport. Il ne voit pas les jetons.

Identifiant de salon : conserver le modèle actuel (code court, secret de salon, relais pinné). Le chiffrement de bout en bout actuel peut rester pour le contenu social. Les commandes de lecture doivent rester authentifiées par membre, pour qu’un invité ne pilote pas le compte Spotify d’un autre : chaque client n’applique les consignes qu’à sa propre session fournisseur.

### 4.3 Ce qui se réutilise du dépôt

- Relais `services/together` : déjà un relais opaque, 8 membres, limitation de débit. À garder, en ajoutant plus tard une identité de membre.
- `services/api` : base pour la présence et les appareils. Les comptes humains, s’ils arrivent, passent par Pocket ID, pas par un mot de passe Seaow.
- Clients : l’interface de salon, la file, les codes d’invitation. Le moteur InnerTube, le solveur JS, le coffre `.seao` et le hors-ligne YouTube sortent du produit pivoté.
- `cdn.seaow.com` : distribution des clients, pas de la musique.

### 4.4 Ce qui ne se réutilise pas

- Résolution `googlevideo`, challenges JS, clients `WEB_REMIX` / `ANDROID_VR`.
- Lecture audio en arrière-plan d’un flux YouTube extrait.
- Paroles LRCLIB dans une session Spotify.
- Fondu enchaîné et égaliseur appliqués au flux Spotify : la politique interdit de modifier le contenu ; l’égaliseur local sur la sortie audio de l’appareil est un sujet à faire valider avant de le promettre.
- TasteEngine alimenté par l’analyse du catalogue Spotify : la politique interdit d’analyser le contenu ou le service Spotify pour profiler les auditeurs.

## 5. Personal aujourd’hui, Business ensuite

| Besoin | Personal | Business |
| --- | --- | --- |
| Prototype Listen Together, 6 comptes Premium autorisés | Oui | Non requis |
| Recherche, playlists, contrôle de lecture, Web Playback SDK | Oui, dans la référence Personal | Oui, référence Business |
| Inviter quelqu’un hors des 5 autorisés | Non, `403` | Oui, après accord |
| Application publique sur `music.seaow.com` | Non | Oui, si l’entreprise et l’intégration sont acceptées |
| Usage commercial | Non | Selon l’accord ; la politique streaming reste stricte |
| YouTube Data API + IFrame | Indépendant de Spotify ; quota Google | Indépendant de Spotify |

Le prototype Personal doit déjà respecter la politique (pas de webcast, pas de paroles tierces, attribution, Premium). Passer en Business élargit l’audience ; cela n’autorise pas à reconstruire un lecteur pirate.

## 6. Écart avec le produit 2.4.10

| Fonction actuelle | Après pivot officiel |
| --- | --- |
| Catalogue YouTube Music complet | Catalogue Spotify du compte lié ; YouTube = vidéos et playlists |
| Lecture audio hors-ligne | Abandonnée, sauf offre officielle future |
| Paroles synchronisées | Abandonnées dans l’expérience Spotify ; YouTube a ses propres sous-titres dans le lecteur |
| Égaliseur, fondu, qualité FLAC | Non garantis ; dépendent de l’appareil Spotify |
| Listen Together | Conservé, recentré sur la synchro de commandes |
| Seaow Connect | Conservé comme télécommande des appareils Seaow, distinct du Spotify Connect |
| Connexion Google cookies | Remplacée par OAuth Spotify et, pour YouTube, OAuth Google + lecteur IFrame |
| Clients Android / desktop | À reconstruire autour du nouveau moteur ; nightly 2.5 ne traite pas ce sujet |

C’est une perte de fonctions réelle. C’est aussi la condition pour que le projet puisse être montré, hébergé et éventuellement ouvert sans dépendre d’une interface que YouTube peut couper.

## 7. Hébergement lié à cette architecture

Le détail Dokploy est dans l’état des lieux. Pour le streaming, trois points suffisent :

- `together.seaow.com` et `api.seaow.com` restent des services Seaow. Ils ne proxifient pas Spotify ni YouTube.
- Les secrets OAuth (secret client Spotify, secret Google) vivent dans Dokploy, jamais dans Git ni dans le client.
- Pocket ID identifie la personne **dans Seaow**. Spotify identifie l’auditeur **dans Spotify**. Les deux liaisons restent séparées, et chacune se révoque séparément.

## 8. Prochaines étapes, par priorité

1. **Trancher le pivot.** Geler les nouvelles fonctions InnerTube. Décider que 2.4.10 / nightly restent un lecteur personnel historique, et que la suite produit est la couche sociale.
2. **Rétablir `together.seaow.com` et `api.seaow.com` sur Dokploy**, sans Caddy hôte, avec volumes nommés, `/health`, WebSocket, et le correctif `ws` de l’API. Sans ces deux noms, aucun salon ne peut être démontré.
3. **Créer l’app Spotify Personal** d’Aurélien (Premium), noter les 5 comptes autorisés, et écrire un prototype minimal : connexion, recherche, lecture locale, salon à deux personnes qui lance le même titre sur deux comptes.
4. **Écrire le contrat d’adaptateur** et le modèle de salon « un fournisseur, lecture sur le compte de chacun », avant de toucher aux clients Flutter ou natifs.
5. **Ouvrir le dossier Business seulement si le prototype Personal est convaincant** et si une entreprise enregistrée peut porter l’app. En parallèle, un essai YouTube IFrame isolé, pour mesurer ce que la synchro vidéo permet vraiment, sans le mélanger à Spotify.

## 9. Sources

- Spotify, paliers Personal et Business : https://developer.spotify.com/personal/documentation/web-api/concepts/access-tiers
- Spotify, annonce du 8 décembre 2026 : https://developer.spotify.com/blog/2026-12-08-updates-to-spotify-for-developers
- Spotify, changelog décembre 2026 : https://developer.spotify.com/personal/documentation/web-api/references/changes/december-2026
- Spotify, liste d’autorisation : https://developer.spotify.com/personal/documentation/web-api/concepts/user-management
- Spotify, référence Personal : https://developer.spotify.com/personal/documentation/web-api/reference
- Spotify, quotas Personal : https://developer.spotify.com/personal/documentation/web-api/concepts/quota-modes
- Spotify, Web Playback SDK : https://developer.spotify.com/documentation/web-playback-sdk
- Spotify, politique développeur : https://developer.spotify.com/policy
- Spotify, Soloist : https://developer.spotify.com/personal/documentation/soloist
- YouTube, politiques développeur : https://developers.google.com/youtube/terms/developer-policies
- YouTube, fonctionnalités minimales du lecteur : https://developers.google.com/youtube/terms/required-minimum-functionality
- YouTube, lecteur IFrame : https://developers.google.com/youtube/iframe_api_reference
- YouTube, Data API : https://developers.google.com/youtube/v3/getting-started
- YouTube, conditions d’utilisation : https://www.youtube.com/t/terms
- YouTube, catalogue des API : https://developers.google.com/youtube/apis
