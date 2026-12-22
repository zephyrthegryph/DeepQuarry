"""Run from the checkout root with the path to medical_reference_export output."""

from html import escape as esc
from collections import defaultdict
import csv
import json
import sys
from pathlib import Path
import re


def read(path):
    return Path(path).read_text(encoding="utf8")


data = json.loads(Path(sys.argv[1]).read_bytes())
cs, ss, ts, ca = [data[x] for x in ("conditions", "symptoms", "triggers", "causes")]


def key(x):
    return x["id"].replace("/datum/affliction/", "")


src = Path("code/content/medical")


def blocks(folder, typ):
    for p in sorted(folder.rglob("*.dm")):
        s = re.sub(r"\\\n\s*", " ", read(p))
        for m in re.finditer(
            r"(?m)^/datum/" + typ + r"/([\w/]+)\s*?\n((?:\t.*\n|\n)*)", s
        ):
            fields = dict(re.findall(r'(?m)^\t(\w+)\s*=\s*"([^"\n]*)"', m[2]))
            yield m[1], fields, m[2]


viral = {k: v for k, v, _ in blocks(src / "contagion", "viral_trait") if "name" in v}
ill = {k: v for k, v, _ in blocks(src / "contagion", "affliction/contagion") if v}
manual = dict(
    zip(
        "tissue_hypoxia untreated_fracture radiation_burns cohesion_loss refactory_depletion orchestrator_damage contamination form_strain flux_sickness profane_corruption seizure apid_infestation appendiceal_sepsis spectral_blight appendicitis food_poisoning revblight core_dormancy acute_pain cytolytic_toxaemia limb_ischemia dissolution withdrawal ear_damage destroyed_eardrum cataracts abnormal_tissue_mass parasitic_organism".split(),
        [
            "Insufficient oxygen reaching tissues",
            "Bone-breaking trauma to a limb before it is set",
            "Radiation exposure",
            "Physical trauma to a nanite swarm",
            "Repair without enough steel",
            "Damage to the orchestrator module",
            "Foreign reagents or material in the swarm",
            "Rapid reshaping or prolonged shapeless form",
            "Technomancer instability",
            "Corruption from cult runes",
            "Excess seizure susceptibility or a direct neurological event",
            "Bee infestation (Beesease)",
            "Inflamed appendix",
            "Revenant infection",
            "Inflammation of an existing appendix",
            "Contaminated food (salmonella)",
            "Revenant blight exposure",
            "Nanite swarm collapse",
            "Stun weapon or severe pain stimulus",
            "GBS infection (viral cytolysin)",
            "Blood flow cut off, including a tourniquet",
            "Water exposure in a susceptible gelatinous body",
            "Loss of an addictive substance after dependence",
            "Acoustic or ear injury",
            "Severe damage to the ear",
            "Clouding of the lens",
            "Tumour growth, including radiation-induced growth",
            "An implanted or acquired parasite",
        ],
    )
)
for x in "arachnid neurotoxic_sting cnidarian_sting spore_irritation slime_dissolution paralytic phoron neurotoxin amatoxin cyanide heavy_metal".split():
    manual[x] = dict(
        arachnid="Giant spider bite",
        neurotoxic_sting="Neurotoxic sting",
        cnidarian_sting="Jellyfish-like sting",
        spore_irritation="Irritant spore inhalation",
        slime_dissolution="Slime feeding",
        paralytic="Paralytic venom",
        phoron="Phoron absorption",
        neurotoxin="Marine neurotoxin exposure",
        amatoxin="Toxic mushroom ingestion",
        cyanide="Cyanide exposure",
        heavy_metal="Accumulated lead or mercury",
    )[x]
rules = defaultdict(list)
for t0 in ts:
    for v in t0["produces"]:
        if t0["id"].endswith("/contagion"):
            continue
        limits = dict(t0["limits"])
        if v["threshold"] is not None:
            if t0["kind"] == "organ damage":
                limits["threshold_pct"] = v["threshold"]
            else:
                limits["threshold"] = v["threshold"]
        if limits.get("metric") in ["temp_above", "temp_below"]:
            if limits["metric"] == "temp_above":
                limits = {
                    "at or above": "the species heat limit (human 42 C, Unathi 46.85 C, Tajaran 21.85 C)"
                }
            else:
                limits = {
                    "at or below": "the species cold limit (human 17 C, Unathi 15 C, Tajaran -58.15 C)"
                }
        fields = [
            k.replace("_", " ")
            + " "
            + (", ".join(str(i) for i in val) if isinstance(val, list) else str(val))
            for k, val in limits.items()
            if val or val == 0 and k != "cumulative"
        ]
        if v["requires_present"]:
            fields.append("requires " + v["requires_present"])
        if v["requires_absent"]:
            fields.append("excludes " + v["requires_absent"])
        fields.append(str(v["chance"]) + "% base")
        rules[key(v)].append(t0["name"] + " (" + ", ".join(fields) + ")")
lookup = {x["id"].split("/affliction_symptom/")[-1]: x["name"] for x in ss}
rows = []


def add(section, title, group, origin, signs, notes, code, details=""):
    rows.append([section, title, group, origin, signs, notes, code, details])


def names(xs):
    return ", ".join(dict.fromkeys(x["name"] for x in xs))


for x in cs:
    k = key(x)
    last = k.split("/")[-1]
    why = list(rules[k])
    name = x["name"]
    if k.startswith("wound/"):
        name = k[6:].replace("/", " ").replace("_", " ") + " (" + name + ")"
        family = k.split("/")[1]
        why.append(
            dict(
                synthetic="Mechanical damage to a synthetic body part",
                internal_bleeding="Vascular trauma inside a limb",
                bruise="Blunt impact",
                burn="Thermal injury",
                cut="Cutting damage",
                puncture="Piercing damage",
            )[family]
        )
        for num, typ in re.findall(
            r"if\((\d+) to [^\n]+\)\n\s*return /datum/affliction/([\w/]+)",
            read(src / "conditions/wounds.dm"),
        ):
            if typ == k and num != "0":
                why[-1] += " starting at " + num + " damage"
        if family in ("burn", "cut", "puncture") and family == last:
            why.append("Family definition")
    elif k.startswith("contagion/"):
        v = ill.get(last, {})
        why.append(
            " / ".join(
                filter(
                    None,
                    [
                        manual.get(last),
                        v.get("agent") if last != "appendicitis" else None,
                        v.get("spread_text"),
                    ],
                )
            )
            or "Exposure to this pathogen"
        )
    elif last in manual and not why:
        why.append(manual[last])
    for chem in x.get("caused_by_reagents", []):
        if "overdose/" in k and any(
            r["id"].startswith("chem/") for r in ca.get("med/cond/" + k, [])
        ):
            continue
        why.append(
            ("Overdose of " if "overdose" in k else "Exposure to ")
            + " + ".join(d["name"] for d in chem["chems"])
        )
    for r in ca.get("med/cond/" + k, []):
        note = (r.get("note") or "").lower()
        if note.startswith("through ") and any(
            rule.lower().startswith(note[8:] + " (") for rule in rules[k]
        ):
            continue
        if not r["id"].startswith("med/trigger/") and not r["id"].startswith(
            "med/reagent/"
        ):
            why.append(r["name"] + (" (" + r["note"] + ")" if r.get("note") else ""))
    if x.get("raised_by"):
        why.append(
            "Risk increased by " + names([z for z in x["raised_by"] if z["raises"]])
        )
    stages = []
    for st in x["stages"]:
        signals = [
            z["name"] + " (" + z["frequency"] + ")"
            for z in st["symptoms"]
            if z.get("frequency")
        ]
        stages.append(
            " · ".join(
                filter(
                    None,
                    [
                        str(st.get("name") or st.get("id") or ""),
                        st.get("description"),
                        ", ".join(signals),
                        ", ".join(st["effects"]),
                    ],
                )
            )
        )
    add(
        "Conditions",
        name,
        " / ".join(filter(None, [x["category"], x["subcategory"]])),
        " OR ".join(dict.fromkeys(why)),
        names(x["symptoms"]) or "No separate symptom pool",
        x["description"],
        k,
        "\n".join(filter(None, stages)),
    )

lesions = read(src / "conditions/lesions.dm")
for k, v, b in blocks(src / "conditions", "affliction/lesion"):
    if "finding_symptom =" not in b:
        continue
    sig = re.search("finding_symptom = /datum/affliction_symptom/([\\w/]+)", b)[1]
    reasons = {
        "contusion": "Blunt or burn damage to an organ",
        "laceration": "Cut or penetration of a solid organ",
        "perforation": "Piercing damage to a hollow organ",
        "necrosis": "Organ tissue death, including advanced infection",
        "ischemic_injury": "Interrupted oxygen supply",
        "toxic_injury": "Toxins damaging a filtering organ",
        "synthetic/component_fault": "Damage to prosthetic components",
    }
    pool = next(
        (
            line
            for line in lesions.splitlines()
            if line.startswith(
                "TYPE_TABLE(/datum/affliction/lesion/" + k + ", lesion_symptom_table"
            )
        ),
        "",
    )
    ns = [lookup[s] for s in re.findall("/datum/affliction_symptom/([\\w/]+)", pool)]
    add(
        "Structural",
        v["name"],
        "Organ damage",
        reasons[k],
        ", ".join(dict.fromkeys([lookup[sig]] + ns)),
        v.get("clinical_description", ""),
        "lesion/" + k,
        "\n".join(
            o.replace("O_", "").lower().replace("_", " ")
            + " — "
            + ", ".join(
                lookup[z]
                for z in re.findall("/datum/affliction_symptom/([\\w/]+)", ss0)
            )
            for o, ss0 in re.findall(r"(\w+) = list\((.*?)\)", pool)
        ),
    )
add(
    "Structural",
    "Surgical incision",
    "Surgery",
    "Opening tissue during surgery",
    "Open incision",
    "Tracked until closed.",
    "surgical_incision",
)
add(
    "Structural",
    "Lost limb",
    "Trauma",
    "Dismemberment or amputation",
    "Missing limb",
    "Structural wound.",
    "wound/lost_limb",
)
for k, sy in {
    "cold": "sneeze",
    "flu": "cough",
    "macrophage": "macrophage",
    "blobspores": "blobspores",
    "agate_rot": "blobspores/agate confusion stimulant heal/water",
    "random/macrophage": "macrophage",
    "random/blob": "blobspores",
    "random/minor": "",
    "random": "",
    "": "",
}.items():
    add(
        "Strains",
        "Engineered " + (k.replace("/", " ").replace("_", " ") or "strain"),
        "Engineered infection",
        "Exposure to a carrier or disease sample",
        ", ".join(
            [viral[z]["name"] for z in sy.split()]
            + (["Variable traits"] if not sy or k.startswith("random") else [])
        ),
        "Additional traits depend on the generated strain."
        if k.startswith("random")
        else "Trait effects depend on the strain and disease stage.",
        "contagion/engineered" + ("/" + k if k else ""),
    )
for k, v in viral.items():
    add(
        "Viral traits",
        v["name"],
        "Engineered disease",
        "A strain carrying this trait",
        v.get("desc")
        or {
            "heal": "Base healing trait",
            "heal/dna": "Repairs genetic damage",
            "size/grow": "Increases size",
            "size/shrink": "Decreases size",
        }[k],
        "",
        "viral_trait/" + k,
    )
for x in ss:
    n = x["name"]
    found = list(
        dict.fromkeys(
            r[1]
            for r in rows
            if r[0] in ["Conditions", "Structural"]
            and (", " + n + ", ") in (", " + r[4] + ", ")
        )
    )
    add(
        "Symptoms",
        n,
        x["category"] or "Clinical",
        ", ".join(found) or "No fixed pool in the catalogue",
        x["scanner_phrase"] or "No scanner phrase",
        x["clinical_description"],
        x["id"].split("/affliction_symptom/")[-1],
        "Registry channels — " + ", ".join(x["audiences"]),
    )

rows.sort(
    key=lambda r: (
        ["Conditions", "Structural", "Strains", "Symptoms", "Viral traits"].index(r[0]),
        r[1].lower(),
    )
)
dest = Path("doc/medical-reference")
assert len(cs) == len([r for r in rows if r[0] == "Conditions"]) and all(
    r[3] and r[4] for r in rows
)
with dest.with_suffix(".csv").open("w", encoding="utf-8-sig", newline="") as f:
    w = csv.writer(f)
    w.writerow(
        [
            "Index",
            "Name",
            "Category",
            "Causes or associated conditions",
            "Symptoms or scanner text",
            "Description",
            "Type key",
            "Stage details",
        ]
    )
    w.writerows(rows)
html = """<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content="width=device-width, initial-scale=1"><title>FluffStation medical reference</title>
<style>*{box-sizing:border-box}body{margin:auto;padding:24px;max-width:1100px;font:16px/1.55 system-ui;color:#162e40;background:#f3f7f8}header{font-size:13px;font-weight:700;letter-spacing:.16em;color:#17635f}h1{font-size:clamp(28px,5vw,44px);margin:.3em 0;line-height:1.1}p{max-width:88ch}nav{position:sticky;top:0;background:#f3f7f8;display:flex;gap:8px;padding:12px 0;flex-wrap:wrap;align-items:center}input,select,button{border:1px solid #9db5bf;border-radius:6px;background:white;font:inherit;padding:9px;min-width:0}input{flex:1;min-width:160px}button{background:#164955;color:white;cursor:pointer}article{background:white;padding:15px 20px;border:1px solid #d5e3e5;margin-bottom:10px;border-radius:8px}h2{font-size:20px;margin:0 0 8px}small,summary{color:#126560;font-weight:600}summary{cursor:pointer}section{white-space:pre-line}article p{margin:5px 0}code{color:#657886;overflow-wrap:anywhere}b{color:#385974}details{margin-top:8px}@media print{nav{display:none}article{break-inside:avoid}}</style>
<header>FLUFFSTATION &nbsp; / &nbsp; MEDICAL DESIGN</header><h1>Conditions and symptoms</h1>
<p>Search for a condition, exposure, drug, symptom or type key. Select Symptoms to look up a sign in reverse. These are game rules. A symptom pool lists possible rolls across stages. An empty pool can still have physical effects. Base chances apply when the associated trigger is eligible. They are not the odds of a condition per round.</p>
<p>Combinations use +. Temperature conditions use species limits. A species with cold immunity cannot develop environmental hypothermia. Scanner channels and private cues are independent. The viral trait index includes family definitions. Random strains, staff-created illnesses and custom combinations have no single fixed symptom list.</p>
<nav><input id=q type=search placeholder="Search all entries" aria-label="Search"><select id=group aria-label="Index"><option value="">All entries</option>"""
for section in dict.fromkeys(x[0] for x in rows):
    html += f'<option value="{section}">{section} ({sum(x[0] == section for x in rows)})</option>'
html += "</select><button id=clear>Reset</button><output id=count></output></nav><main>"
for row in rows:
    section, title, group, origin, signs, notes, k, detail = [
        esc(str(v or "")) for v in row
    ]
    a, b = (
        ("Associated conditions", "Scanner")
        if section == "Symptoms"
        else ("Cause", "Effect" if section == "Viral traits" else "Possible symptoms")
    )
    html += f'<article data-kind="{section}"><small>{section} &nbsp; / &nbsp; {group}</small><h2>{title}</h2><p><b>{a}</b> &nbsp; {origin}</p><p><b>{b}</b> &nbsp; {signs}</p>'
    if notes or detail:
        html += f"<details><summary>Description and details</summary><p>{notes}</p><section>{detail}</section></details>"
    html += f"<code>{k}</code></article>"
html += """</main><script>
const q=document.getElementById('q'), group=document.getElementById('group'), items=Array.from(document.querySelectorAll('article'),el=>[el,el.textContent.toLowerCase()]);
function update(){
 const words=q.value.toLowerCase().trim().split(/\\s+/);let n=0;
 for(const [el,txt] of items){el.hidden=!!(group.value&&el.dataset.kind!==group.value)||!words.every(w=>txt.includes(w));if(!el.hidden)n++}
 document.getElementById('count').textContent=n+' results';
 window.scrollTo(0,0);
}
q.oninput=group.onchange=update;document.getElementById('clear').onclick=()=>{q.value=group.value='';update()}; update();
</script></html>"""
dest.with_suffix(".html").write_text(html, encoding="utf8")
