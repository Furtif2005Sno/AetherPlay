# Notes de version AetherPlay

Chaque version commence par une ligne « ## x.y.z ». La section de la version
installée est affichée une fois après la mise à jour (fenêtre « Nouveautés »)
et toutes restent lisibles dans Réglages > À propos et mises à jour.

## 1.0.12

Émulateurs : la version nightly pour les jeux récents.

- Eden, Azahar et Dolphin peuvent installer aussi leur version de développement (nightly), à côté de la stable : Réglages › Émulateurs › « Installer aussi la nightly ». Tes sauvegardes, clés et firmware sont partagés.
- Quand les deux sont installées, la fiche du jeu affiche « Eden : Stable » : un clic (ou A) passe ce jeu sur la nightly, et il se lancera toujours avec.
- La version par défaut se règle par émulateur dans Réglages.
- L'installation de Dolphin marche de nouveau (son site bloquait les téléchargements automatiques).

## 1.0.11

Éditeur de Mii : souris, corps et RomM.

- À la souris, l'éditeur affiche de vrais boutons (Annuler, Fermer, Copie, Supprimer) ; à la manette, rien ne change.
- Les curseurs se règlent en glissant, à la molette ou avec − / +, et le Mii change en direct.
- Le Mii en entier : un corps à sa taille et sa corpulence, et une caméra Tête / Buste / En pied qui glisse d'un plan à l'autre. On le fait tourner en glissant sur l'aperçu.
- Annuler (Select) défait le dernier changement.
- « Vers RomM » range tes Mii dans Firmware / BIOS de la Switch sur RomM, un fichier par Mii à son nom ; « Depuis RomM » les récupère.

## 1.0.10

Nouveauté : l'éditeur de Mii.

- Réglages › Switch › « Ouvrir l'éditeur de Mii » : crée, modifie et supprime tes Mii, à la manette comme à la souris.
- Les Mii sont dessinés avec les graphismes de ton propre firmware Switch : coiffures, yeux, sourcils, bouche, nez, lunettes, barbes, rides et maquillage, avec une vignette pour chaque forme et la palette de couleurs officielle.
- LT / RT tournent la tête ; un clavier à l'écran permet d'écrire le nom à la manette.
- Y enregistre les Mii dans Eden ; ceux créés dans l'émulateur sont gardés. Ils sont pris en compte au prochain démarrage de l'émulateur.

## 1.0.9

Nouveauté : firmware et clés Switch automatiques.

- Au lancement d'un jeu Switch (ou Switch 2), l'émulateur sans firmware reçoit celui de la console, pris dans Firmware / BIOS sur RomM (le .zip, quel que soit son nom). Il est remplacé quand celui de RomM change ; un firmware installé à la main n'est pas touché.
- Les clés (prod.keys) les plus récentes de RomM remplacent des clés plus anciennes, dans Eden comme dans Eglantine.
- Le firmware débloque les applis système d'Eden, comme l'éditeur de Mii (Outils › Launch Applet › Mii Editor).

## 1.0.8

Corrections.

- L'affichage ne reste plus décalé quand une liste change de taille (filtres, rangées de l'accueil, recherche, fenêtre agrandie).
- Commandes N64 : RT maintenu transforme A, B, X et Y en boutons C ; le schéma l'indique maintenant.
- Le schéma des commandes précise que chaque jeu n'utilise qu'une partie des boutons.

## 1.0.7

Correction.

- Les jeux d'une console s'affichent tous en défilant : à la molette (et ensuite à la manette), une partie de la grille restait vide, sans jaquettes, sur les consoles avec beaucoup de jeux.
- La grille se recalcule quand la fenêtre change de taille.

## 1.0.6

Commandes, menu en jeu et filtres.

- Commandes : un schéma de manette montre ce que fait chaque bouton dans le jeu, pendant sa préparation et dans « Commandes » sur la page du jeu (pour les consoles dont AetherPlay connaît les touches).
- Menu en jeu (option, dans Réglages) : maintenir Select + Start 1 seconde met le jeu en pause et affiche un menu par-dessus l'émulateur : reprendre, sauvegarde rapide, charger, quitter, avec les commandes du jeu.
- Filtres : X sur la page d'une console ouvre un panneau pour filtrer les jeux (sur cet appareil, favoris, genre, joueurs, région, langue, statut) et les trier.
- Wii (option) : dans Dolphin, chaque manette devient une Wiimote avec Nunchuk, pointeur au stick droit, secouer avec RB ; une manette avec gyroscope bouge aussi la Wiimote.

## 1.0.5

Nouveau logo.

- Logo redessiné, plus simple et dans le style de l'appli : une manette blanche traversée par l'anneau violet → orange. Une version simplifiée reste lisible en petit (barre des tâches, menu Démarrer).
- Windows : l'icône du bureau et du menu Démarrer se met à jour après l'installation (Windows gardait l'ancienne).
- Artworks pour Steam (capsules, hero, logo, icône), aussi disponibles sur SteamGridDB.

## 1.0.4

Corrections.

- Fini les menus bloqués après une partie : une touche restée enfoncée sur la manette du téléphone (Wi-Fi ou web) en quittant le jeu empêchait toutes les manettes, même physiques, de répondre. Seules les touches tenues à la fin du jeu sont ignorées, le temps de les relâcher.
- Les jaquettes du diaporama d'une console ne tremblent plus.

Lancement d'un jeu.

- Nouvelle carte de lancement sous le bouton Jouer : étape en cours, pourcentage et une seule barre du début à la fin (Jeu, Sauvegarde, Émulateur, Lancement). Le bouton passe de « Préparation… » à « En cours… ».
- Barres au style de l'époque de la console, qui se remplissent cran par cran en 8-bit, 16-bit et Windows XP, avec le reflet de Windows 7 et un fondu violet → orange en moderne. Elles vont maintenant jusqu'au bout à 100 %.
- En naviguant ailleurs, le lancement s'affiche comme un téléchargement (jaquette, étape, barre, croix pour annuler).

Interface.

- Sons de navigation discrets, à activer dans Réglages > Affichage.

## 1.0.3

Corrections.

- SteamOS / Linux : la manette du téléphone (Wi-Fi) a enfin les bons boutons dans RetroArch. R ouvrait le menu et Z (L2) ne faisait rien : AetherPlay lui donne maintenant son propre profil RetroArch.
- La fenêtre de mise à jour affiche toutes les notes de la nouvelle version (avant, une seule ligne), et la fenêtre « Nouveautés » aussi.
- Les notes de version se lisent jusqu'à la dernière ligne (la fin restait hors d'atteinte).
- Barre du haut en verre fumé flouté : les jeux passent dessous en se fondant dans le flou.

## 1.0.2

Nouvelle manette téléphone.

- Nouveau design, le même sur Android, iPhone et la manette web : boutons en verre aux couleurs de la console, symboles PlayStation bien centrés, fond sombre avec un halo de la couleur de la console.
- S'adapte à tous les écrans : téléphone, tablette, iPad, Samsung Fold, Surface Duo. Les commandes restent sous les pouces et à taille de doigt, la charnière d'un pliable est évitée, et l'écran DS / Wii U prend toute la place libre au milieu.
- Barre du haut plus lisible : numéro de joueur, nom du jeu et gros boutons Quitter, Fond, Personnaliser.

Mises à jour.

- Nouvelle fenêtre de mise à jour et de nouveautés : plus de textes qui se chevauchent, notes en liste lisible, version affichée, barre de téléchargement avec le pourcentage.
- Fini les deux AetherPlay ouverts après une mise à jour (Linux, Mac) et le message « moteur arrêté » pendant l'installation sur Windows : AetherPlay se ferme proprement, s'installe et se rouvre tout seul.
- AetherPlay ne s'ouvre plus deux fois : le relancer ramène la fenêtre déjà ouverte.

Interface.

- Le fondu sous la barre du haut ne touche plus les titres (« Continuer à jouer »…).

## 1.0.1

Corrections.

- SteamOS (mode Jeu) : les jeux voient les vraies manettes (console portable, manette externe, téléphones) et plus les manettes virtuelles de Steam. Fini les manettes en double, la désactivation d'une manette qui coupait toutes les autres, et les téléphones sans effet en jeu. Option dans Réglages > Manettes pour laisser Steam Input gérer comme avant.
- Fin de partie : le bandeau affiche le résultat de l'envoi de la sauvegarde puis disparaît (il restait sur « Synchronisation de la sauvegarde… »). Une sauvegarde envoyée en arrière-plan ne rouvre plus le bandeau, juste une notification.
- Icônes des consoles affichées dans la version installée (Windows, Mac, SteamOS).

## 1.0.0

Nouvelle interface native, pensée d'abord pour la manette.

- Interface entièrement réécrite : plus rapide, plus légère, fluide sur les consoles portables (ROG Ally, Steam Deck).
- Accueil : Continuer à jouer, Plateformes et Récemment ajoutés, avec la jaquette du jeu en fond.
- Transition animée en ouvrant une console : son icône rejoint l'en-tête.
- Page du jeu reprise de la 0.8.21 : jaquette, région, langues, statut, note, difficulté et marque-page, puis les onglets Aperçu, Fichiers, Media, Notes, Sauvegardes et Métadonnées.
- Télécharger un jeu à l'avance depuis sa page : l'anneau se remplit autour du bouton, pause et reprise sans recommencer (même après une coupure ou un changement de connexion, avec vérification d'intégrité), puis une croix pour le supprimer de l'appareil.
- Suivi des téléchargements en haut à droite pendant la navigation, et pastille sur les jaquettes : bleue si le jeu est sur l'appareil, en pointillés sinon.
- Bulles d'aide au survol des boutons ronds ; « En cours » a maintenant une icône d'horloge.
- LB / RB changent d'onglet sur la page du jeu, LT / RT passent au jeu précédent ou suivant.
- Barres de progression du lancement dans le style de l'époque de la console (option : remplissage du bouton Jouer).
- Réglages refaits : lancement, affichage, manette, manettes et joueurs, émulateurs, émulateur par console, clés Switch, stockage local, serveur et diagnostic.
- Manettes et joueurs : téléphones Android, manette web par QR code (affiché à la demande) et ordre des joueurs.
- Chaque manette a un surnom rigolo (« Panda Ninja », « Turbo Patate »…), affiché dans les réglages et sur la manette du téléphone ; « Autre nom » en donne un autre.
- Une manette peut être désactivée : elle n'apparaît plus du tout dans les jeux (pas de joueur, rien dans l'émulateur).
- RetroArch : AetherPlay fixe les joueurs (une manette par joueur dans l'ordre choisi), fini les manettes fusionnées, fantômes ou celle de la console portable prise par erreur. Option pour revenir au choix de RetroArch.
- Notifications de sauvegarde : envoyée sur RomM, récupérée depuis RomM, conflit ou échec de synchronisation, avec le nom du jeu.
- Notifications : icône et couleur par type (invitation, sauvegarde, téléchargement, erreur…) et liste en menu déroulant sous la cloche.
- Premier lancement : bienvenue, connexion à RomM (adresse, compte, mot de passe gardé dans le trousseau), choix et installation des émulateurs.
- Réglages > Compte : changer de serveur ou de compte, se déconnecter.
- Clavier virtuel à la manette pour écrire (connexion) ; au clavier et à la souris, il ne s'affiche pas.
- Apps Android et iOS : nouveau logo et style de la v1, surnom de la manette affiché (et « Désactivée » si elle est coupée dans AetherPlay).
- Apps Android et iOS : ouverture en portrait, passage en paysage seulement quand la manette s'affiche.
- App Android : un seul mode de connexion à la fois, Wi-Fi ou Bluetooth, au choix en haut de l'écran (fini les touches envoyées deux fois).
- Jouer à distance et invitations, notifications du serveur RomM (cloche en haut à droite).
- Mises à jour avec leurs notes de version, et cette fenêtre de nouveautés après chaque mise à jour.
- Les collections sont retirées ; les statistiques restent discrètes à côté des plateformes.
