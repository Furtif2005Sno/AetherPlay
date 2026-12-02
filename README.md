# AetherPlay

Client desktop (Windows / macOS Apple Silicon) pour [RomM](https://github.com/rommapp/romm) : l'interface est celle de RomM elle-même (embarquée depuis RomM 5.4.1, voir `romm-ui/AETHERPLAY.md`), et le bouton **Jouer** télécharge la ROM puis la lance dans un émulateur local, avec synchronisation des sauvegardes.

Stack : **Tauri 2** (backend Rust). AetherPlay implémente `window.rommNative`, le contrat « desktop shell » prévu par RomM.

Licence : **AGPL-3.0** (comme RomM, dont l'interface est reprise).

## Télécharger

- **Windows** : [AetherPlay-Windows.msi](https://github.com/Furtif2005Sno/AetherPlay/releases/latest/download/AetherPlay-Windows.msi)
- **Mac** (Apple Silicon) : [AetherPlay-Mac.dmg](https://github.com/Furtif2005Sno/AetherPlay/releases/latest/download/AetherPlay-Mac.dmg)
- **SteamOS / Linux** (Steam Deck, ROG Ally…) : [AetherPlay-SteamOS.AppImage](https://github.com/Furtif2005Sno/AetherPlay/releases/latest/download/AetherPlay-SteamOS.AppImage)
- **Android** (le téléphone comme manette) : [AetherPlay-Android.apk](https://github.com/Furtif2005Sno/AetherPlay/releases/latest/download/AetherPlay-Android.apk)
- **iPhone** (manette, Wi-Fi) : [AetherPlay-iOS.ipa](https://github.com/Furtif2005Sno/AetherPlay/releases/latest/download/AetherPlay-iOS.ipa), à installer avec [SideStore](https://sidestore.io)

Ces liens donnent toujours la dernière version.

## Développement

```sh
npm install
npm --prefix romm-ui ci
npm --prefix romm-ui run build
npm run tauri dev      # lancer en dev
npm run tauri build    # générer l'installeur
```

## Structure

- `romm-ui/`: interface de RomM 5.4.1 embarquée (voir `romm-ui/AETHERPLAY.md`)
- `src-tauri/src/shell.rs` + `bridge.js`: sert l'interface RomM sur `romm://`, relaie l'API vers le serveur, fournit `window.rommNative`
- `src-tauri/src/romm.rs`: client API RomM (ROM, téléchargement, sauvegardes)
- `src-tauri/src/emulators.rs` + `catalog.json`: catalogue d'émulateurs, choix par plateforme, lancement
- `src-tauri/src/config.rs`: réglages (mot de passe stocké dans le trousseau de l'OS)
- `src/`: pages propres à AetherPlay (adresse du serveur, assistant d'émulateurs, fenêtre de réglages : émulateurs, stockage)

## Avancement

- [x] Connexion au serveur RomM, mot de passe dans le trousseau de l'OS
- [x] Bibliothèque par plateforme, covers, recherche
- [x] Téléchargement avec progression + cache local
- [x] Lancement de l'émulateur configuré (RetroArch avec cores par plateforme)
- [x] ROMs multi-fichiers : zip extrait, choix auto du fichier (m3u/cue/chd/iso…, EBOOT.BIN PS3, plus gros .nsp Switch), .m3u généré pour les multi-disques
- [x] Synchronisation des sauvegardes avec RomM (restauration avant la partie, envoi après) : dossiers par émulateur dans `catalog.json`, à vérifier sur chaque émulateur
- [x] Installation automatique des émulateurs (assistant au premier lancement, sources dans `sources.json`) ; cores RetroArch téléchargés à la demande
- [x] Choix de l'émulateur par console, dossiers de saves modifiables
- [x] Mises à jour/DLC Switch chargées sans installation (Eden/Eglantine, `external_content_dirs`)
- [x] Gestion du cache des ROMs (onglet Stockage)
- [x] CI de build Windows + macOS + Linux (AppImage), release avec liens directs
- [x] Interface pilotable à la manette (navigation RomM ; manette lue par AetherPlay sur macOS/Linux), Select+Start pour quitter un jeu
- [x] Joueur 1 d'Eden/Eglantine réglé automatiquement sur la manette branchée

## Manette Android et RetroTogether

L'app Android (`android/`, protocole dans `android/PROTOCOL.md`) fait du téléphone une manette :

- **Bluetooth** : le téléphone devient une vraie manette sans fil, pour Windows, Mac ou SteamOS. Première fois : dans l'app, « Rendre le téléphone visible », puis sur l'ordinateur, réglages Bluetooth > Ajouter un appareil > « AetherPlay Manette ».
- **Wi-Fi** : l'app trouve AetherPlay sur le réseau. Tape une seule fois le code affiché dans Réglages > AetherPlay > Manette Android. La manette change d'aspect selon la console du jeu lancé (SNES, N64, PlayStation, Switch…) et affiche la jaquette. Le Wi-Fi pilote aussi les menus et sert de secours sans Bluetooth (manette virtuelle sous SteamOS, ou Windows avec [ViGEmBus](https://github.com/nefarius/ViGEmBus)).
- **Personnaliser** (icône réglages de la manette) : glisser les boutons, les agrandir ou les réduire, réglages gardés par console.
- **Deuxième écran** (Windows) : pour la DS (melonDS) et le GamePad Wii U (Cemu), l'écran tactile s'affiche sur le téléphone au milieu des boutons, et on touche directement dessus. Il suffit que le téléphone soit connecté au lancement du jeu.
- **RetroTogether** : chaque téléphone connecté est un joueur (J1, J2…). AetherPlay attribue les manettes aux joueurs dans l'ordre, pour RetroArch, Eden, Eglantine, PCSX2, DuckStation et Dolphin (GameCube). Cemu, RPCS3, melonDS et Azahar se règlent pour l'instant dans l'émulateur.

## Manette iPhone

L'app iPhone (`ios/`, SwiftUI, projet généré par XcodeGen) reprend la manette Android en Wi-Fi seulement : iOS ne laisse pas une app se déclarer manette Bluetooth. Mêmes dispositions par console, silhouette ou jaquette en fond, styles de boutons, Personnaliser (glisser pour déplacer, pincer pour redimensionner), numéro de joueur, deuxième écran DS / Wii U (Windows).

- **Installation :** installer SideStore sur l'iPhone, puis ouvrir `AetherPlay-iOS.ipa` avec SideStore. Avec un identifiant Apple gratuit, SideStore renouvelle l'app tous les 7 jours.
- **Connexion :** même réseau Wi-Fi que l'ordinateur, ou l'ordinateur connecté au partage de connexion de l'iPhone (utile sur un réseau qui isole les appareils). L'adresse IP peut aussi être tapée à la main.
- **Jeux :** les touches passent par la manette virtuelle d'AetherPlay (SteamOS, ou Windows avec ViGEmBus). Sur Mac, l'iPhone ne pilote que les menus.

## Interface console

AetherPlay se pilote entièrement à la manette, comme une console :
- **Commandes affichées en bas à droite**, selon le contexte (A ouvrir / valider, B retour, X options du jeu, Y rechercher, LB / RB onglets, LT / RT page, Start menu), avec les noms de boutons de la manette branchée (Xbox, PlayStation, Nintendo). Une action indisponible n'est jamais affichée.
- **Focus jamais perdu :** il revient tout seul après une fenêtre, un changement de page ou un retour (sur l'élément d'avant) ; une fenêtre ou un menu ouvert bloque les boutons qui agiraient derrière ; un même appui vu par deux manettes (Steam Input…) ne compte qu'une fois ; après un jeu, rien ne réagit tant que les boutons ne sont pas relâchés.
- **Clavier virtuel** : A sur un champ de texte (recherche…) ouvre un clavier AZERTY à la manette ; le texte arrive au fil de la frappe. X efface, Y espace, LB majuscule, RB symboles et accents, Start valide, B ferme.
- **Plein écran** : F11, le bouton en haut à droite ou Réglages › AetherPlay › Affichage (gardé au démarrage suivant).
- **Barre du haut** : manettes (et batterie quand elles la donnent), connexion au serveur RomM, date et heure.

## Manette web (sans app)

Pour ceux qui ne veulent pas installer d'app : AetherPlay sert aussi la manette sous forme de page web, sur le même port (47820). Dans Réglages › AetherPlay, scanner le QR code avec le téléphone (iPhone ou Android, même Wi-Fi) : la page s'ouvre avec le code d'association déjà rempli.

- Mêmes dispositions par console, silhouette ou jaquette, styles et couleurs par bouton, Personnaliser (glisser, pincer à deux doigts), numéro de joueur, deuxième écran DS / Wii U.
- Aucun geste du navigateur pendant le jeu : ni zoom, ni défilement, ni sélection, ni menu d'appui long, même avec plusieurs doigts. Téléphone en portrait (rotation bloquée) : la manette se tourne d'elle-même.
- Sur iPhone, Partager › « Sur l'écran d'accueil » l'ouvre en plein écran comme une app. Sur Android, elle passe en plein écran au premier toucher.
- Wi-Fi uniquement (pas de Bluetooth dans un navigateur), pas de vibration sur iPhone. Désactivable dans les réglages.

## Jeu à distance (netplay)

Sur la page d'un jeu, **Jouer à distance** lance la partie en hôte dans RetroArch (NES, SNES, N64, GB/GBA, Mega Drive, PS1…). Les autres utilisateurs du même serveur RomM voient l'invitation dans AetherPlay et cliquent sur **Rejoindre** : chacun fait tourner le jeu, seules les touches passent par Internet.

- Pas de port à ouvrir : la partie passe par un serveur relais de RetroArch, protégée par un mot de passe aléatoire.
- L'invitation est une note publique sur le jeu dans RomM, retirée à la fin de la partie.
- La sauvegarde de l'invité n'est pas envoyée (elle contient la partie de l'hôte).
- Selon l'émulateur :
  - RetroArch (consoles rétro) : automatique, par un relais (rien à ouvrir) ;
  - PPSSPP (PSP) : automatique, multijoueur ad hoc via le serveur socom.cc (choisir le mode local dans le jeu) ;
  - Flycast (Dreamcast) : automatique, GGPO en connexion directe (même réseau ou VPN comme NetBird/Tailscale) ;
  - Dolphin (GameCube/Wii) : Dolphin s'ouvre prêt (pseudo, adresse, jeu), un clic sur Héberger / Connecter dans sa fenêtre Netplay ; connexion directe (UPnP, même réseau ou VPN) ;
  - Eden / Eglantine (Switch) et Azahar (3DS) : salon multijoueur prérempli, un clic dans le menu Multijoueur (Créer un salon / Connexion directe) ;
  - pas de netplay : PCSX2, DuckStation, Cemu, melonDS, RPCS3, xemu.

## Lancement d'un jeu

- Pendant la préparation (ROM, sauvegarde, core), une barre au style de l'époque de la console remplace le bouton Jouer : pixels Game Boy (8 bits), rayures SNES (16 bits), blocs façon XP (32/64 bits), vert brillant façon Windows 7 (années 2000), barre fine (récentes). Option « Barres de chargement rétro » dans Paramètres > AetherPlay > Affichage.
- En naviguant ailleurs, la progression reste visible en haut à droite : clic pour revenir au jeu, croix pour annuler.

## Firmware et clés depuis RomM

Déposés dans l'onglet Firmware / BIOS de la console sur RomM, ils sont installés au premier lancement qui en a besoin :
- PS3 : le `PS3UPDAT.PUP` est installé dans RPCS3 (`--installfw`, sans fenêtre) s'il n'a pas encore de firmware ;
- Switch / Switch 2 : `prod.keys` (et `title.keys`) installés dans Eden / Eglantine s'ils n'ont pas de clés.

Les clés ne sont jamais incluses dans AetherPlay : elles restent sur ton serveur.

## Hors ligne et sauvegardes

- AetherPlay s'ouvre sans connexion au serveur (train, avion) : bibliothèque et pages de jeux telles qu'elles étaient à la dernière connexion, « Hors ligne » en haut à droite. Les jeux déjà téléchargés se lancent (fiche du jeu gardée dès que sa page a été ouverte en ligne ou qu'il a été lancé une fois).
- Hors ligne, la sauvegarde locale est utilisée ; elle est envoyée à RomM dès que le serveur répond (vérifié toutes les 3 minutes), sans attendre le prochain lancement du jeu.
- Une copie locale des sauvegardes est gardée à chaque fin de partie (les 5 dernières par jeu, dossier `save-copies` des données d'AetherPlay).
- Conflit (joué hors ligne ici et ailleurs entre-temps) : la partie la plus récente reste la sauvegarde de RomM, l'autre est gardée dans RomM en copie « conflit » (emplacement `aetherplay-conflit`). Rien n'est écrasé.
- La page d'un jeu se met à jour quand une sauvegarde est envoyée, quand le serveur revient, et toutes les 90 secondes.

## Mises à jour et DLC

Rangement conseillé dans RomM : un dossier par jeu avec le jeu de base, et dedans `update/` et `dlc/`. AetherPlay lance le jeu de base (pas le `.m3u` que RomM ajoute au zip) et charge les mises à jour et DLC de ces dossiers.

Quand RomM range les mises à jour et DLC d'un jeu comme des ROMs séparées du même jeu (versions liées), AetherPlay les télécharge aussi avec le jeu :
- Switch et Switch 2 (Eden, Eglantine) : chargées avec le jeu (contenu externe), sans installation ;
- 3DS (Azahar) : fichiers `.cia` installés une fois (`azahar -i`) ;
- Wii U (Cemu) : titres décompressés (`code/content/meta`) copiés dans `mlc01` ; les paquets chiffrés (`.app/.tmd`) restent à installer depuis Cemu.

Une ROM est reconnue comme mise à jour ou DLC par son nom (`[UPD]`, `[DLC]`, `v131072`, `(V1.4.0)`…, `V1.0.0` = jeu de base), ou si elle est plus petite que le jeu.

## Réglages par jeu

- Sur la page d'un jeu, « Émulateur pour ce jeu » : émulateur, plein écran et options de lancement propres à ce jeu (vide = ceux de la console).
- « Ouvrir l'émulateur » le lance seul pour changer ses propres réglages (Eden et Eglantine gardent aussi des réglages par jeu : clic droit sur le jeu > Propriétés).
- Eden et Eglantine démarrent en région Europe et en français, tant que la région ou la langue n'a pas été choisie dans l'émulateur (option dans Paramètres > Lancement des jeux).

## Consoles portables et Linux

- Résolution de la fenêtre (Paramètres > AetherPlay > Affichage) : 1280 × 720, 1280 × 800, 1920 × 1080…, en mode fenêtré ; en plein écran l'écran garde sa résolution.

- Les émulateurs installés en Flatpak (Dolphin, PCSX2, DuckStation, PPSSPP, RPCS3, Cemu, melonDS, Azahar, Eden, Flycast, xemu) sont détectés tout seuls et lancés avec `flatpak run`.
- « Installer » prend Flathub pour Dolphin (GameCube/Wii), et pour les autres si l'option « Installer en Flatpak » est activée (sinon l'AppImage, comme avant).


- **Taille de l'interface** : sur une console portable sous Linux (ROG Ally, Legion Go, Steam Deck…, sous SteamOS, Bazzite ou un bureau KDE), l'interface est agrandie toute seule selon l'écran (1080p → 150 %). Réglable dans Réglages › AetherPlay › Affichage (Auto, 75 à 200 %).
- **Effets visuels allégés** : sous Linux, sans flous ni fond animé par défaut, le navigateur intégré (WebKitGTK) étant lent avec. Désactivable au même endroit.
- **Fichiers ouverts** : WebKitGTK garde un fichier ouvert par morceau d'image ; avec des centaines de jaquettes il dépassait la limite par défaut de Linux (1024), d'où lenteurs et plantages (« Too many open files »). AetherPlay relève cette limite au maximum permis au démarrage.

## SteamOS : installation

1. Passer en **mode Bureau**, télécharger `AetherPlay-SteamOS.AppImage` (lien ci-dessus) et le ranger, par exemple dans `~/Applications`.
2. Clic droit sur le fichier > Propriétés > Permissions > cocher « Exécutable ».
3. Ouvrir Steam > Jeux > « Ajouter un jeu non-Steam à ma bibliothèque » > Parcourir > choisir l'AppImage.
4. Revenir en **mode Jeu** et lancer AetherPlay depuis la bibliothèque : plein écran, tout se fait à la manette (Steam + X pour le clavier virtuel à la première connexion).

Les émulateurs s'installent depuis Réglages > AetherPlay (versions AppImage), les données restent dans `~/.local/share` et `~/.config`. Le mot de passe RomM est gardé dans `~/.local/share/aetherplay/credentials.json` (lisible par vous seul) car le mode Jeu n'a pas de trousseau.

## macOS : premier lancement

L'app n'est pas notarisée par Apple. Au premier lancement : Réglages Système > Confidentialité et sécurité > « Ouvrir quand même », ou :

```sh
xattr -dr com.apple.quarantine "/Applications/AetherPlay.app"
```
