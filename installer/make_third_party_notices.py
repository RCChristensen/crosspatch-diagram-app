"""Regenerates installer/THIRD-PARTY-NOTICES.txt: every package that ends up in the program, with its licence, and the
licence texts (identical texts shared). Run from anywhere:  python3 installer/make_third_party_notices.py
Needs the packages already downloaded (it asks cargo metadata with --offline)."""
import json, os, subprocess, glob, hashlib, collections
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.chdir(root)
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--offline", "--filter-platform", "aarch64-apple-darwin"], text=True))
pkgs = {p["id"]: p for p in meta["packages"]}
# Only the packages that end up in the program (normal dependencies of the root crate, not dev/build-only tools).
resolve = {n["id"]: n for n in meta["resolve"]["nodes"]}
seen = set()
stack = [meta["resolve"]["root"]]
while stack:
    i = stack.pop()
    if i in seen:
        continue
    seen.add(i)
    for d in resolve[i]["deps"]:
        if any(k.get("kind") in (None, "normal") for k in d["dep_kinds"]):
            stack.append(d["pkg"])
        elif any(k.get("kind") == "build" for k in d["dep_kinds"]):
            pass
rows = []
for i in sorted(seen, key=lambda x: pkgs[x]["name"]):
    p = pkgs[i]
    if p["name"] == "diagramcraft":
        continue
    d = os.path.dirname(p["manifest_path"])
    files = []
    for pat in ("LICEN[SC]E*", "COPYING*", "NOTICE*", "UNLICENSE*", "LICENCE*", "license*", "copying*"):
        files += glob.glob(os.path.join(d, pat))
    files = sorted(set(f for f in files if os.path.isfile(f)))
    rows.append((p["name"], p["version"], p.get("license") or "(see crate)", p.get("repository") or "", files))
texts = collections.OrderedDict()
for name, ver, lic, repo, files in rows:
    for f in files:
        try:
            t = open(f, encoding="utf-8", errors="replace").read().strip()
        except Exception:
            continue
        h = hashlib.sha256(t.encode()).hexdigest()
        texts.setdefault(h, [t, []])[1].append(f"{name} {ver}")
out = []
out.append("THIRD-PARTY NOTICES for DiagramCraft\n")
out.append("DiagramCraft is built from the open-source packages listed below. Each is used under the licence shown; the full licence\ntexts follow the list. Where a package carries a copyright notice in its licence text, that notice applies to it.\n")
out.append("Fonts inside the egui toolkit: Ubuntu Light (Ubuntu Font Licence 1.0), Hack (MIT / Bitstream Vera), Noto Emoji (SIL Open Font\nLicence 1.1) and egui's icon fonts (MIT); their licence texts are in the epaint_default_fonts package below.\n")
out.append("Packages that publish no licence file of their own (the egui, objc2, accesskit families and a few others) are licensed under\nthe licence named for them in the list below (MIT, Apache-2.0, Zlib...); the standard text of each of those licences is included\nbelow, and the authors' own copyright notices are in the source repositories linked in the list. Where a package offers a choice\n(for example \"MIT OR Apache-2.0\" or \"Apache-2.0 OR GPL-2.0-only\") DiagramCraft uses it under the permissive choice (MIT,\nApache-2.0, BSD or Zlib), never the GPL.\n")
out.append(f"PACKAGES ({len(rows)})\n")
for name, ver, lic, repo, files in rows:
    out.append(f"  {name} {ver}  —  {lic}" + (f"  —  {repo}" if repo else ""))
out.append("\nLICENCE TEXTS\n")
for h, (t, who) in texts.items():
    lst = ", ".join(who[:12]) + (f" and {len(who) - 12} more" if len(who) > 12 else "")
    out.append("=" * 100)
    out.append(f"Applies to: {lst}")
    out.append("=" * 100)
    out.append(t)
    out.append("")
# Fonts shipped inside egui: include their licence files too.
for f in glob.glob(os.path.expanduser("~/.cargo/registry/src/*/epaint_default_fonts-*/fonts/*.txt")):
    t = open(f, encoding="utf-8", errors="replace").read().strip()
    h = hashlib.sha256(t.encode()).hexdigest()
    if h not in texts:
        out.append("=" * 100)
        out.append(f"Font licence file: {os.path.basename(f)} (epaint_default_fonts)")
        out.append("=" * 100)
        out.append(t)
        out.append("")
open(os.path.join(root, "installer/THIRD-PARTY-NOTICES.txt"), "w").write("\n".join(out) + "\n")
no_text = [r[0] for r in rows if not r[4]]
print(len(rows), "packages;", len(texts), "distinct licence texts; no licence file found for:", no_text)
lics = collections.Counter(r[2] for r in rows)
for l, n in lics.most_common():
    print(n, l)
