# AetherPlay v1.0.0 — interface native Slint

Objectif : remplacer l'interface web (RomM Vue dans une WebView, lente sous WebKitGTK/Linux) par une interface **native Slint**, fluide sur Windows, macOS et Linux (ROG Ally), avec un **fond animé GPU**, pensée **manette d'abord**. Le moteur Rust actuel (lancement, sauvegardes, netplay, émulateurs, firmware, hors ligne) est gardé.

Règles :
- **la release v1.0.0 contient TOUTES les fonctions de la v0.8.21** (paramètres complets, manettes et ordre des joueurs, manettes téléphone, émulateurs, sauvegardes, hors ligne, jeu à distance, firmware…) **plus** les nouveautés v1 : rien ne doit être perdu ;
- reprendre tout ce qui existe dans les versions 0.8.x (look sobre de la v0.8.21, fond flouté animé de la jaquette, barres rétro, suivi de lancement…) et le brancher sur la nouvelle interface ;
- l'app actuelle reste la version par défaut tant que la v1 n'a pas toutes les fonctions (option « nouvelle interface » en attendant) ;
- chaque écran est entièrement utilisable à la manette, sans impasse ni élément sauté ;
- **garder les tuiles de plateformes** et leur illustration de console reconnaissable d'un coup d'œil.

## Identité visuelle (v1)

Fichiers dans `docs/brand/` :
- `aetherplay-logo.svg` : le logo (décembre 2026) : manette blanche traversée par l'anneau violet → orange, sur tuile noire
- `aetherplay-logo-small.svg` : version simplifiée pour 32 px et moins (manette plus grande, anneau épais, un seul bouton)
- `aetherplay-mark.svg` : le symbole seul, sans tuile (en-tête de l'appli, apps mobiles), pour fond sombre
- `aetherplay-mark-cutout.svg` : le symbole avec de vrais trous (croix, boutons, passage de l'anneau), pour n'importe quel fond
- `aetherplay-icon-square.svg` : carré plein (icône iOS, le système arrondit les coins)
- `aetherplay-logo-1024.png` : PNG 1024 px
- `icons/` : `icon.ico` (Windows : 16-32 px en version simplifiée, 48 px et plus en complet), `icon.icns` (macOS), PNG toutes tailles, icônes Android et iOS (générés par `tauri icon`)
- `steam/` : artworks pour Steam / SteamGridDB (capsule 600×900, capsule large 920×430, hero 1920×620, logo transparent, icône)
- `aetherplay-wordmark.svg` : logo + « Aether » blanc + « Play » en dégradé violet → orange

Thème : mélange du violet de RomM et de l'orange d'OrionIT, couleurs prises sur le logo :

| Rôle | Couleur |
|---|---|
| Primaire (violet RomM) | `#8833EF` |
| Accent (orange OrionIT) | `#F97202` |
| Dégradé de marque (mot « Play », halo de focus, barres de progression, boutons principaux) | `#8833EF` → `#F97202` |
| Fonds (bleu nuit du logo) | `#191144` (le plus sombre), `#22155B`, `#2F2377` (surfaces) |
| Succès / mise en avant | `#FCAB34` (jaune) |
| Erreur | `#E52F39` (rouge) |

- [ ] Appliquer logo + icônes à l'app, à l'installeur et aux apps mobiles (au passage à la v1)
- [ ] Thème Slint construit sur ces couleurs (+ version contraste élevé)

---

## 0. Socle

- [ ] Crate `aetherplay-ui` (Slint) dans le workspace, à côté de `src-tauri` ; build Windows / macOS / Linux AppImage en CI
- [ ] Séparer le moteur Rust de Tauri : module `core` (config, romm, launch, saves, netplay, emulators, extras, firmware, offline) appelable sans WebView
- [ ] Client API RomM natif (auth basique + session, cache hors ligne, images en cache disque) — reprendre `romm.rs` + le cache du proxy
- [ ] Chargement d'images asynchrone (jaquettes, logos, fonds) avec cache mémoire + disque, décodage hors thread UI
- [ ] Rendu : backend GPU (Skia ou femtovg), vsync, mesure i/s en mode debug
- [ ] Thème RomM-like (couleurs, typo, rayons) + thème contraste élevé
- [ ] Mise à l'échelle (auto sur console portable, 75–400 %), résolution de fenêtre, plein écran, F11
- [ ] Fond animé GPU (shader), désactivable / auto-coupé sur batterie et en « effets allégés »
- [ ] Traductions FR (et EN), formats de date fr-FR
- [ ] Journal `aetherplay.log`, gestion des plantages

## 1. Moteur de focus manette (prioritaire)

- [ ] Entrées manette natives (gilrs déjà là) : croix, stick (avec accélération), A/B/X/Y, LB/RB, LT/RT, Start/Select
- [ ] Graphe de focus par écran : zones (barre du haut, rangées, grilles, panneaux), déplacements prévisibles, aucun élément sauté
- [ ] Mémoire du focus par écran / rangée (retour = même jeu sélectionné)
- [ ] Défilement auto qui garde le focus visible et centré ; grilles virtualisées (milliers de jeux)
- [ ] Répétition croix réglable (délai, vitesse), bouclage optionnel en fin de rangée
- [ ] Boutons constants : A valider, B retour (jamais d'impasse), X options, Y recherche, Start menu, LB/RB onglets, LT/RT page
- [ ] Barre de touches contextuelle (glyphes Xbox / PlayStation / Nintendo selon la manette)
- [ ] Focus très visible (zoom + halo + contour, ~120 ms), sons de navigation désactivables, vibration à la validation
- [ ] Listes de choix en panneau plein écran (pas de petits menus déroulants)
- [ ] Clavier à l'écran manette (AZERTY, suggestions)
- [ ] Combinaison quitter le jeu (Select + Start), garde après un jeu (manette relâchée)
- [x] Gestion des joueurs (prototype, à tester avec de vraies manettes) : ordre des manettes (J1, J2…), manettes détectées, batterie, réordonner à la manette (reprendre `players.rs` / réglages v0.8.21)
- [ ] Souris / tactile possibles mais jamais nécessaires
- [ ] Simulateur de manette (WebSocket) branché sur l'UI native pour des parcours de test automatiques

## 2. Écrans (parité avec l'app actuelle)

- [ ] Premier lancement : adresse du serveur, connexion, choix des émulateurs (installation auto)
- [ ] Barre du haut : logo, heure/date, onglets centrés, manettes + batterie, connexion (Hors ligne), batterie système, avatar
- [ ] **Accueil** : Continuer à jouer, Plateformes, Récemment ajoutés (rangées horizontales) ; statistiques du serveur (nombre de jeux et de plateformes) discrètes à côté du titre Plateformes — **pas de collections** (inutiles, alourdissent l'interface)
- [ ] **Plateformes** : grille des tuiles de consoles (design actuel conservé), pastille verte « jouable » (émulateur installé)
- [ ] **Plateforme** : en-tête, grille des jeux, filtres / tri, lettres A–Z, onglet Firmware / BIOS
- [x] **Recherche** (clavier manette en carte flottante, résultats) — prototype
- [ ] **Page de jeu** : jaquette, infos, Jouer, Jouer à distance, Émulateur pour ce jeu, favoris / statut, onglets Aperçu, Fichiers, Médias, Notes, Sauvegardes, Patcheur?, Métadonnées, versions liées
- [ ] **Lancement** : barres rétro par époque, étapes (ROM, décompression, mises à jour/DLC, firmware, sauvegarde, core), annulation, suivi en haut à droite pendant la navigation
- [x] **Paramètres AetherPlay** (écran Réglages Slint, via `--engine` ; reste : mises à jour, changement de serveur avec l'écran de connexion) : émulateurs (installer / Flatpak / choisir / retirer / dossier de sauvegardes / importer), émulateur par console, lancement (plein écran, Europe/français, Flatpak), affichage (taille, résolution, effets, barres rétro), manette (ordre des joueurs, combinaison), manettes téléphone (code, QR, manette web, Bluetooth, ViGEm), clés Switch, stockage (cache ROMs, images), journal, mises à jour
- [ ] Paramètres RomM utiles : profil, interface, notifications (le reste — administration, scan, sources de métadonnées, logs serveur — reste sur le site RomM, lien « Ouvrir RomM dans le navigateur »)
- [ ] Notifications / invitations de jeu à distance, pop-up de mise à jour
- [ ] Mode hors ligne : bibliothèque et pages depuis le cache, badge Hors ligne

## 3. Nouvelles fonctions v1

- [ ] **Télécharger** un jeu à l'avance : ROM (+ décompression), mises à jour / DLC, firmware / clés, sauvegarde RomM mise en place, fiche gardée pour le hors ligne
- [ ] **File d'attente** de téléchargements (ordre, annuler, retirer), progression dans le suivi en haut à droite
- [ ] Jeu téléchargé = icône **coche** → panneau : Ouvrir le dossier / Supprimer la copie locale (confirmation) / Annuler
- [ ] Indicateur « prêt hors ligne » sur les tuiles

## 4. Moteur (déjà en Rust, à brancher)

- [ ] Lancement + émulateurs, Flatpak, réglages par jeu, région Europe / FR (Eden, Eglantine)
- [ ] Jeux en dossier (update/, dlc/, .m3u RomM ignoré), ROMs liées (mises à jour / DLC), extraction avec progression
- [ ] Firmware depuis RomM (.PUP RPCS3, clés Switch)
- [ ] Sauvegardes : restauration, envoi, conflits (la plus récente reste), copies locales, envois en attente, hors ligne
- [ ] Jeu à distance : RetroArch, PPSSPP, Flycast, Dolphin, Eden/Eglantine, Azahar
- [ ] Manettes : SDL (processus isolé), téléphones (Wi-Fi, Bluetooth, web), second écran, ordre des joueurs
- [ ] Mises à jour automatiques (vérification AppImage en CI conservée)

## 5. Prototype (première session)

- [x] Fenêtre Slint + fond animé GPU + barre du haut (`aetherplay-ui/`, look sobre v0.8.21, jaquette floutée « fumée » animée, onglets Accueil / Plateformes / Recherche, manettes + batterie, liaison serveur, batterie système)
- [x] Accueil : rangée Continuer à jouer + rangée Plateformes + Récemment ajoutés (vraies données RomM, jaquettes en cache disque, accueil instantané depuis le cache) + stats serveur
- [x] Grille d'une plateforme (virtualisée, pages de 120 jeux chargées à la demande)
- [x] Page de jeu minimale + bouton Jouer (moteur existant via `aetherplay --engine`) + barre rétro par époque + suivi en haut à droite — lancement réel à tester
- [x] Moteur de focus manette sur ces écrans (gilrs, répétition + accélération, LB/RB, LT/RT, Y recherche), bulle de touches, clavier à l'écran AZERTY
- [ ] Mesures : i/s et mémoire sur Windows et ROG Ally (objectif 60 i/s constant, démarrage < 2 s)

## 6. Sortie

- [ ] Option « nouvelle interface » dans l'app actuelle (bêta), retours sur la console
- [ ] Parité atteinte → v1.0.0, l'interface web disparaît
- [ ] README et captures mis à jour
