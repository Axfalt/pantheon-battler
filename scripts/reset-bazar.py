"""Empty the Bazar server's DynamoDB table for a new season.

Every item lives in the partition pk = "bazar": accounts, names, sessions, post histories,
the shop and its slots, the reserve, the event feed and the GM journal. This saves all of them
to a JSON backup, then deletes them. Needs the AWS CLI with credentials for the account that
holds the table (the one Terraform used).

    python scripts/reset-bazar.py                 # backup, asks, then deletes
    python scripts/reset-bazar.py --dry-run       # backup and count only

Close the GM tool's tabs first: an open GM tool still holding the old journal would send it
back to the emptied server. The site drops each browser's old-season data by itself (web/core.js).
"""
import argparse, datetime, json, os, subprocess, sys, tempfile, time

p = argparse.ArgumentParser()
p.add_argument("--table", default="pantheon-bazar")
p.add_argument("--region", default="eu-west-3")
p.add_argument("--profile", default=None)
p.add_argument("--dry-run", action="store_true")
p.add_argument("--yes", action="store_true", help="don't ask before deleting")
a = p.parse_args()
for s in (sys.stdout, sys.stderr):
    s.reconfigure(encoding="utf-8")


def aws(*args):
    cmd = ["aws", "dynamodb", *args, "--region", a.region, "--output", "json"]
    if a.profile:
        cmd += ["--profile", a.profile]
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
    if r.returncode != 0:
        sys.exit(f"aws {args[0]} a échoué :\n{r.stderr.strip()}")
    return json.loads(r.stdout) if r.stdout.strip() else {}


# Everything in the partition (the CLI follows the pages by itself).
res = aws("query", "--table-name", a.table, "--consistent-read",
          "--key-condition-expression", "pk = :p",
          "--expression-attribute-values", json.dumps({":p": {"S": "bazar"}}))
items = res.get("Items", [])
kinds = {}
for it in items:
    sk = it["sk"]["S"]
    k = sk.split("#")[0]
    kinds[k] = kinds.get(k, 0) + 1

os.makedirs("target", exist_ok=True)
stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
backup = os.path.join("target", f"bazar-backup-{stamp}.json")
with open(backup, "w", encoding="utf-8") as f:
    json.dump(items, f, ensure_ascii=False)
print(f"{len(items)} éléments sauvegardés dans {backup}")
for k, n in sorted(kinds.items()):
    print(f"  {k}: {n}")

if a.dry_run or not items:
    sys.exit(0)
if not a.yes:
    answer = input(f"Tout supprimer de la table {a.table} ? Tapez son nom pour confirmer : ")
    if answer.strip() != a.table:
        sys.exit("Annulé : rien n'a été supprimé.")

keys = [{"pk": it["pk"], "sk": it["sk"]} for it in items]
done = 0
for i in range(0, len(keys), 25):
    req = {a.table: [{"DeleteRequest": {"Key": k}} for k in keys[i:i + 25]]}
    for _ in range(8):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as t:
            json.dump(req, t)
        try:
            out = aws("batch-write-item", "--request-items", f"file://{t.name}")
        finally:
            os.unlink(t.name)
        req = out.get("UnprocessedItems") or {}
        if not req:
            break
        time.sleep(1)  # the table's write capacity is small: wait and send the rest
    else:
        sys.exit(f"Des suppressions restent en attente après {done} : relancez le script.")
    done += len(keys[i:i + 25])
    print(f"\r{done}/{len(keys)} supprimés", end="", flush=True)
print("\nLa table est vide : le Bazar repart de zéro.")
