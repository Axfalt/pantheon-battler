# Pantheon Battler

Auto battler joué sur le forum de MyHordes : le MJ poste la boutique et les combats, les
joueurs répondent avec leurs ordres. Ce projet contient le moteur de règles et un simulateur
d'équilibrage avec des bots.

## Utilisation

```sh
cargo build --release
./target/release/pantheon-battler roster              # tableau des unités
./target/release/pantheon-battler sample --seed 3     # une partie avec son journal complet
./target/release/pantheon-battler sample --forum      # les combats au format forum (Twino), prêts à coller
./target/release/pantheon-battler duels --tier 1      # duels 1 contre 1 au sein d'un rang
./target/release/pantheon-battler games -n 20000      # rapport d'équilibrage
./target/release/pantheon-battler games --fixed Ténacité-moyen --count 3   # 3 joueurs sur la même stratégie
./target/release/pantheon-battler --data autre/ games # tester une variante des données
./target/release/pantheon-battler arena -n 2000       # simulation du mode Arène
./target/release/pantheon-battler fight --a-file A.txt --b-file B.txt --dice 12,3,77,45,9,100 --forum
                                                      # un défi de l'Arène, comme la page web
./target/release/pantheon-battler shop --level 1 --level 2 --players 8 --page 12
                                                      # les boutiques d'une page du Bazar
                                                      # (--stock reserve.json : exemplaires restants,
                                                      #  --seed N : refaire un tirage)
```

Les réglages d'équilibrage sont dans `data/units.toml` et `data/rules.toml` : pas besoin de
recompiler (sauf pour la page web, qui embarque les données).

## Page de combat (mode Arène)

En ligne : <https://pantheon-battler.chaton.ninja/> (GitHub Pages : à chaque push sur
`main` qui touche `web/`, `.github/workflows/pages.yml` copie `web/` dans la branche `gh-pages`,
que Pages sert telle quelle).

`web/` est un site statique en français, sans dépendance : onglets **Combat** (rejoue un défi à
partir des deux compositions et des six dés, donne le texte pour le forum, le bilan et les
compositions mises à jour ; les créatures se glissent dans les 4 emplacements de chaque joueur)
et **Aide**. Le code commun (moteur, aperçu du forum, infobulles) est dans `web/core.js`.

`web/gm_tool/` contient les outils des MJ, sans lien depuis la page des joueurs : tirage des
boutiques du Bazar, réserve commune et journal des actions. Le journal est gardé sur le serveur
du Bazar (`server/`), commun à tous les MJ (sans serveur : dans le navigateur seulement), et la
réserve est recalculée en le rejouant ; la boutique et la réserve y sont publiées pour les
joueurs, et les messages qu'ils confirment reviennent dans le journal.

La page fait tourner le vrai moteur
Rust compilé en WebAssembly : pour les mêmes entrées, la page et `pantheon-battler fight`
donnent exactement le même texte.

- `src/compo.rs` : format des compositions (lecture tolérante, erreurs et avertissements).
- `src/challenge.rs` : seed (Σ (dé − 1) × 100^(5 − i), attaquant d'abord), combat, bilan
  (🏆, ✨, séries, Rancune, Offrande, Pillage…) et texte du forum.
- `src/bazar.rs` : tirage des boutiques du Bazar (rang selon le niveau, unité en proportion
  des exemplaires restants) et message du forum ; le simulateur `arena` utilise le même tirage.
- `src/api.rs` : API JSON (`info`, `parse`, `format`, `fight`, `shop`) commune à la page
  (`wasm/`, exports bruts `pb_alloc`, `pb_call`, `pb_free`) et à la commande cachée
  `pantheon-battler api` (une requête JSON par ligne).

Construire après chaque changement du moteur ou des données (les fichiers construits sont
versionnés, l'hébergeur n'a rien à compiler) :

```sh
rustup target add wasm32-unknown-unknown   # une seule fois
scripts/build-web.sh                       # ou : pwsh scripts/build-web.ps1
```

Le script compile `web/engine.wasm`, l'intègre en base64 dans `web/engine-wasm.js` (la page
marche donc aussi depuis `file://`), puis lance `scripts/verify-web.mjs` : chaque défi de
référence de `tests/defis/<cas>/` (`a.txt`, `b.txt`, `dice.txt`, `expected.txt` produit par
`fight --forum`) doit donner exactement `expected.txt`, et 2 000 défis tirés au hasard doivent
donner la même réponse par la page et par la CLI, octet pour octet.

Tester en local : ouvrir `web/index.html`, ou `python -m http.server -d web 8000` puis
<http://localhost:8000/>.

Autre serveur : copier `deploy.env.example` en `deploy.env` (jamais versionné), le remplir, puis
`scripts/deploy-web.sh` (reconstruit, vérifie, demande confirmation et envoie `index.html`,
`app.js`, `style.css` et `engine-wasm.js`). `--dry-run` montre ce qui serait envoyé. La page
n'a besoin d'aucun réglage serveur ; HTTPS est conseillé pour les boutons « Copier ».

## Vocabulaire

- **Faveurs** 🙏 : la monnaie. **Essence divine** ✨ : les vies des joueurs. **PV** ❤ : les
  points de vie d'une unité.
- **Archétypes** : 🌳 Ténacité (ex-Croissance) · 💀 Zombie (ex-Cycle) · 🎲 Chance · 🔒 Contrôle · 🐺 Revanche,
  et les petits archétypes (champ `role` des unités, un palier à 2) : 🏰 Protecteur · 🗡️ Guerrier · 🩹 Soigneur.
- **Ordres** : `acheter`, `vendre`, `relancer`, `investir N`, `aligner` /
  `réserver`.

## Règles telles qu'implémentées

- Dégâts = max(ATQ − DÉF, `min_damage`), et 0 pour une unité à 0 ATQ (ou moins). La DÉF
  s'applique aux attaques comme aux dégâts des capacités.
- Les PV sont entièrement restaurés au début de chaque combat ; seuls les bonus permanents
  sont conservés.
- Les unités sont alignées de gauche à droite ; la position compte.
- Début de combat : Dévoration → Bonne étoile → Souffle de vie / Corps du monde → petits
  archétypes → Phalange → Pétrification → Emprise (chacune simultanée). La Phalange est
  recalculée pendant le combat, avant chaque coup et après chaque attaque.
- Puis les camps attaquent à tour de rôle, en commençant par celui qui a le plus d'unités
  (tirage au sort en cas d'égalité). À son tour, un camp attaque avec son unité la plus à
  gauche qui n'a pas encore attaqué, puis la suivante à sa droite, et ainsi de suite ; une
  fois que toutes ont attaqué, on recommence par la gauche. L'attaquant frappe un ennemi
  au hasard, qui riposte en même temps. Au-delà de `max_fight_steps` attaques, c'est un
  match nul.
- Une attaque : choix de la cible → Gel (sur la cible), Forge, Remède → Démesure (ATQ doublée
  ou divisée par deux pour le combat) → coups simultanés (Regard de pierre) → Néant et
  Châtiment des unités tuées par ces coups → Têtes repoussantes → Représailles (dégâts reçus
  renvoyés si l'unité reste sur le terrain) et Effroi → Fascination, Chaos et Hydromel →
  Sève/Cœur de chêne et Coup de chance/Fortune de l'attaquant s'il est en vie → Momification →
  morts → libération des proies du Minotaure dont l'équipe adverse est morte.
- Une mort : un Minotaure rend d'abord sa proie ; une unité anéantie (Néant) disparaît sans
  rien déclencher ; sinon Cendres et Festin, puis Renaissance, Éternel retour ou mort
  définitive (Offrande) ; Héritage à chaque mort ; puis Danse macabre, Gardien et
  Profanation chez les autres alliés. Une unité anéantie est perdue pour de bon si son camp
  perd le combat.
- Dévoration : le Minotaure avale une unité du terrain au hasard (alliée ou ennemie) et gagne
  ses stats (⭐ : le double) ; la proie revient quand il meurt ou quand son équipe adverse est
  morte. Une Pétrification annule la prochaine attaque du camp visé (son tour est perdu).
- Renaissance ramène l'unité avec 1 PV et se perd ; Festin (Sæhrímnir) la redonne.
- Souffle de vie (Ka) : si le Ka et l'allié survivent, une part du bonus (`keep`) devient permanente
  (une fois par jour, suivi par `Unit::gave` dans l'Arène). Pot d'or ne paie que si le
  Leprechaun était au dernier combat du jour (`Unit::fought`).
- Réserve commune (`pool_per_player`, proportionnelle au nombre de joueurs, au moins
  `merge_copies`) : les offres sont tirées parmi les exemplaires restants, pondérées par leur
  nombre, et les offres non achetées y retournent en fin de phase de boutique. Les unités
  vendues, disparues, transformées ou éliminées y retournent aussi. Les récompenses de fusion
  et les copies du Changelin en sortent. Les joueurs font leurs achats l'un après l'autre,
  dans un ordre tiré au sort à chaque manche.
- Boutique : les faveurs sont investies peu à peu ; atteindre un seuil fait monter le niveau
  dès la manche suivante, et l'excédent est reporté. Seuils : `upgrade_threshold` (8 puis 12 faveurs ; trois niveaux depuis la saison 1).
- Réserve (`reserve_size`) : unités gardées qui ne combattent pas, ne déclenchent pas leurs
  mots-clés, ne comptent pas pour les synergies et ne donnent pas accès aux ordres. Une unité
  achetée va sur le terrain s'il y a de la place, sinon en réserve ; réorganiser est gratuit.
  Les fusions comptent les exemplaires des deux côtés. Vendre depuis la réserve déclenche
  quand même les effets « à la vente ».
- Fusion : acheter le 3e exemplaire identique les fusionne en une unité ⭐ : stats de base et
  effets des mots-clés multipliés par `merge_power` de son rang (par ex. ×2 : Renaissance deux
  fois, deux attaques ennemies annulées par la Pétrification), plus le meilleur bonus
  permanent des exemplaires. Le joueur reçoit aussi une unité aléatoire du rang suivant.
- Ascension (`top_merge_wins`, activé) : fusionner trois unités de rang 3 fait gagner la
  partie à la fin de cette phase de boutique ; pas de combats cette manche-là, les autres
  joueurs sont classés selon leur situation.
- Fin de boutique (tick quotidien de l'Arène) : les Changelins agissent d'abord (copie d'un
  allié de rang 1 seulement ; une copie peut compléter une fusion), puis Vigueur (et
  Bénédiction, inutilisée), seulement pour un joueur qui a combattu ce jour-là.
- Ténacité : Peau dure plafonne chaque coup reçu ; Souffle de vie et Corps du monde donnent
  leurs stats au début du combat ; Forge et Remède agissent avant chaque attaque ; Têtes repoussantes
  donnent de l'ATQ à chaque blessure encaissée.
- Pas de plafond de faveurs (`favor_cap` absent de rules.toml) ; Magot rapporte des
  intérêts (et ignorerait un plafond s'il était remis).
- Synergies (`[[synergy]]` dans rules.toml) : aligner assez d'unités d'un archétype donne un
  mot-clé au joueur, à 2 puis 4 unités. Un palier remplace le palier inférieur qui donne le même
  mot-clé, sinon ils s'ajoutent. Revanche : Endurance (−1✨) puis Résilience (−3✨), min 1.
- Déchaînement (Cthulhu, Élan) : au début du combat, toute l'armée gagne +1⚔ +1❤ pour ce combat
  par défaite d'affilée (💔 de la composition), au plus `max` fois ; rien de permanent. Le mode
  manches (`games`) garde son ancienne version (bonus par défaite de la partie).
- Essence divine : 25✨ au départ. Une défaite coûte 1✨ par rang de chaque unité adverse encore
  debout (une unité ⭐ compte double) ; un match nul coûte à chaque joueur le numéro de la manche.
- À chaque manche, les joueurs encore en vie sont appariés au hasard ; avec un nombre impair,
  l'un d'eux affronte une copie fantôme du terrain d'un autre (seul le vrai joueur est
  concerné).
- Classement final : les survivants selon leur essence divine (✨) puis leurs victoires, puis
  les éliminés, du dernier au premier.

## Bots

24 stratégies = archétype favori (aucun, « Générique », ou l'un des 5) × plan de boutique
(bas : n'investit jamais, moyen : investit ses restes jusqu'au niveau 2, haut : investit ses
restes jusqu'au niveau 3, le plus haut, ruée : investit avant d'acheter, jusqu'au niveau 3). Pendant la première moitié de la partie, les bots Revanche
n'achètent que des unités Revanche une fois qu'ils en alignent deux.
Les bots sont volontairement simples : ils repèrent les gros déséquilibres, pas les subtils.
