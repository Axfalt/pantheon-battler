"""Builds the unit review (French, for the GM) from the engine's `info` answer and an arena
simulation report. Usage (from the repo root, after cargo build --release):
  echo '{"op":"info"}' | target/release/pantheon-battler api > target/info.json
  target/release/pantheon-battler arena -n 4000 > target/arena.txt
  python scripts/make-review.py target/info.json target/arena.txt revue-saison1.md
The section « Ce qui a changé » comes from scripts/review-changes.md, kept by hand."""
import json
import os
import re
import sys

info_path, sim_path, out_path = sys.argv[1:4]
d = json.load(open(info_path, encoding='utf-8'))
sim = open(sim_path, encoding='utf-8').read()
roster = d['roster']
syn = d['synergies']

MAIN = ['🌳 Ténacité', '💀 Zombie', '🎲 Chance', '🔒 Contrôle', '🐺 Revanche', '🌀 Élan']
SMALL = ['🏰 Protecteur', '🗡️ Guerrier', '🩹 Soigneur']
PANTHEONS = ['Égyptien', 'Gréco-Romain', 'Gaulois', 'Scandinave', 'Grands Anciens']

# Per-unit simulation figures: "| 🐂 Minotaure | 3 | … | 4.5 % | 2.42 | 7.6 % |".
units_sim = {}
for line in sim.splitlines():
    cells = [c.strip() for c in line.strip().strip('|').split('|')]
    if len(cells) == 6 and cells[1].isdigit() and '%' in cells[3]:
        name = cells[0].split(' ', 1)[1]
        units_sim[name] = (cells[3], cells[4], cells[5])
arch_sim = {}
in_arch = False
for line in sim.splitlines():
    if line.startswith('## '):
        in_arch = line.startswith('## Par archétype')
        continue
    if in_arch and line.startswith('| ') and '%' in line:
        cells = [c.strip() for c in line.strip().strip('|').split('|')]
        arch_sim[cells[0]] = (cells[1], cells[2])
header = re.search(r'# Arène : (\d+) parties, (\d+) joueurs, (\d+) jours', sim)
draws = re.search(r'matchs nuls par partie : ([\d.]+)', sim)

out = []
w = out.append
w('# Pantheon Battler · revue des unités, saison 1')
w('')
w(f"Moteur {d['version']} · données {d['data_hash']} · {len(roster)} unités. Généré à partir des données du jeu "
  "(`data/units.toml`, `data/rules.toml`) : les textes des pouvoirs sont ceux de la page de combat.")
w('')
if header:
    w(f"Chiffres de simulation : {header.group(1)} parties de mode Arène, {header.group(2)} joueurs, {header.group(3)} jours "
      f"({draws.group(1) if draws else '?'} matchs nuls par partie). À lire avec prudence : les joueurs simulés "
      "n'exploitent pas tout (ils n'ont pas trouvé les abus de la saison 0 et ne visent pas les petits archétypes).")
w('')
w('**Lecture des colonnes de simulation** : *Terrains* = part des terrains finaux qui alignent l\'unité ; '
  '*Place* = place moyenne de ses détenteurs (1 = premier, 3,5 = moyenne, plus bas = mieux) ; '
  '*Gagnants* = part des terrains vainqueurs qui l\'alignent.')
w('')

# ---- What changed since the first review, kept by hand next to this script.
changes = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'review-changes.md')
if os.path.exists(changes):
    out.extend(open(changes, encoding='utf-8').read().rstrip().splitlines())
    w('')

# ---- Synergies.
w('## Les archétypes et leurs synergies')
w('')
w('| Archétype | 2 unités | 4 unités | Top 1 simulé | Place moy. |')
w('|---|---|---|---|---|')
for a in MAIN:
    tiers = {s['count']: s for s in syn if s['archetype'] == a}
    two = tiers.get(2)
    four = tiers.get(4)
    cell = lambda s: f"**{s['name']}** : {s['text']}" if s else '—'
    top, place = arch_sim.get(a, ('—', '—'))
    w(f"| {a} | {cell(two)} | {cell(four)} | {top} | {place} |")
for a in SMALL:
    two = next((s for s in syn if s['archetype'] == a and s['count'] == 2), None)
    w(f"| {a} *(petit)* | **{two['name']}** : {two['text']} | — | — | — |")
w('')
generic = arch_sim.get('Générique')
if generic:
    w(f"Part équitable : 16,7 % de Top 1 et une place moyenne de 3,50 (joueurs « Générique » : {generic[0]}, {generic[1]}).")
    w('')

# ---- Grid: archetype × rank.
w('## Vue d\'ensemble : archétype × rang')
w('')
w('Une unité à plusieurs archétypes apparaît dans chacun (en *italique* quand ce n\'est pas son archétype principal).')
w('')
w('| Archétype | Rang 1 | Rang 2 | Rang 3 | Total |')
w('|---|---|---|---|---|')
for a in MAIN + SMALL:
    row = []
    total = 0
    for t in (1, 2, 3):
        names = []
        for u in roster:
            if u['tier'] == t and a in u['archetypes']:
                main = u['archetypes'][0] == a
                names.append(f"{u['emoji']} {u['name']}" if main else f"*{u['emoji']} {u['name']}*")
        total += len(names)
        row.append(' · '.join(names) or '—')
    w(f"| {a} | {' | '.join(row)} | {total} |")
w('')

# ---- Grid: pantheon × rank.
w('## Panthéons × rang')
w('')
w('| Panthéon | Rang 1 | Rang 2 | Rang 3 | Total |')
w('|---|---|---|---|---|')
for p in PANTHEONS:
    counts = [sum(1 for u in roster if u['pantheon'] == p and u['tier'] == t) for t in (1, 2, 3)]
    w(f"| {p} | {' | '.join(map(str, counts))} | {sum(counts)} |")
w('')
w('Le rang 1 de sa mythologie fixe le choix de l\'unité de départ gratuite.')
w('')

# ---- Units, rank by rank, grouped by main archetype.
costs = {u['tier']: u['cost'] for u in roster}
for t in (1, 2, 3):
    w(f"## Rang {t} · {costs[t]}🙏")
    w('')
    for a in MAIN + SMALL:
        units = [u for u in roster if u['tier'] == t and u['archetypes'][0] == a]
        if not units:
            continue
        w(f"### {a}")
        w('')
        for u in units:
            others = u['archetypes'][1:]
            also = f" · aussi {', '.join(others)}" if others else ''
            w(f"#### {u['emoji']} {u['name']} · rang {u['tier']}")
            w(f"*{u['cost']}🙏 · {u['pantheon']}{also}* · **{u['atk']}⚔ / {u['hp']}❤ / {u['def']}🛡**")
            w('')
            for k in u['details']:
                w(f"- **{k['name']}** ({k['when'].lower()}) : {k['text']}")
            if not u['details']:
                w('- Aucun pouvoir.')
            if u['star_allowed']:
                m = u['star_power']
                star = f"⭐ {u['atk'] * m}⚔ / {u['hp'] * m}❤ / {u['def'] * m}🛡"
                changed = [k for k, b in zip(u['details_star'], u['details']) if k['text'] != b['text']]
                if changed:
                    star += ' · ' + ' ; '.join(f"{k['name']} : {k['text']}" for k in changed)
                w(f"- {star}")
            else:
                w('- ⭐ impossible : fusionner trois exemplaires est une Ascension (+5🏆).')
            s = units_sim.get(u['name'])
            if s:
                w(f"- Simulation : terrains {s[0]} · place {s[1]} · gagnants {s[2]}")
            w('')

# ---- Simulation ranking.
w('## Classement simulé des unités')
w('')
w('Trié par place moyenne des détenteurs (meilleures d\'abord).')
w('')
w('| Unité | Rang | Archétypes | Terrains | Place | Gagnants |')
w('|---|---|---|---|---|---|')
ranked = sorted((u for u in roster if u['name'] in units_sim), key=lambda u: float(units_sim[u['name']][1]))
for u in ranked:
    s = units_sim[u['name']]
    w(f"| {u['emoji']} {u['name']} | {u['tier']} | {' / '.join(u['archetypes'])} | {s[0]} | {s[1]} | {s[2]} |")
w('')

open(out_path, 'w', encoding='utf-8').write('\n'.join(out) + '\n')
print(out_path, len(out), 'lignes')
