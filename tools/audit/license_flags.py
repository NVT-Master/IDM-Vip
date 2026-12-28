import json
import sys

d = json.load(open(sys.argv[1], encoding="utf-8"))
needles = ["MPL", "LGPL", "GPL", "BSL", "CDLA", "OFL", "Ubuntu-font", "0BSD", "CC0"]
for p in d["packages"]:
    lic = p["license"]
    if any(x in lic for x in needles):
        print(p["name"], p["version"], "|", lic, "|", p["repository"])
print("missing:", d["missing_or_unknown_license"])
