# score.py FOLDER ANSWERS [-v] : what `plottracer read --to json` gave for the random ternary diagrams of make.py, against their truth.
import json,math,os,sys
F,O=sys.argv[1:3]; T=json.load(open(F+"/truth.json")); n=ax=nm=rg=pts=got=ghost=0; bad=[]
for f,t in sorted(T.items()):
    n+=1; p=f"{O}/{f}.json"; said=open(f"{O}/{f}.txt").read() if os.path.exists(f"{O}/{f}.txt") else ""
    truth=[tuple(q) for s in t["series"].values() for q in s]; pts+=len(truth)
    placed="corners are placed" in said; ax+=placed; r=json.load(open(p)) if os.path.exists(p) else {"series":[]}
    P=[q for s in r["series"] for q in s["points"]]; V=[]
    keys=[k for k in P[0] if k not in("Series","Marker")] if P else []
    named=[k.split(" (")[0].strip().lower() for k in keys[:3]]==[x.lower() for x in t["names"]]; nm+=named
    for q in P: V.append([q[k] for k in keys[:3]])
    big=max((max(v) for v in V),default=0); right=placed and (not V or not t["numbers"] or (big>1.5)==t["hundred"]); rg+=bool(V) and right
    left=[tuple(x/(100 if (big>1.5) else 1) for x in v) for v in V]; hit=0
    for q in truth:
        b=min(left,key=lambda v:max(abs(a-c) for a,c in zip(v,q)),default=None)
        if b and max(abs(a-c) for a,c in zip(b,q))<=.02: hit+=1; left.remove(b)
    got+=hit; ghost+=len(left)
    if hit<len(truth) or left or not named or not right: bad.append((f,f"{hit}/{len(truth)}",f"+{len(left)}","" if named else keys[:3],"" if right else "range", t["at"]))
print(f"{n} diagrams | corners placed {ax} | all names right {nm} | range right {rg} | points {pts}: within 2% {got}, and {ghost} that are none")
if "-v" in sys.argv: [print(*b) for b in bad]
