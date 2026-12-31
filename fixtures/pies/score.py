"""How many of random_pies.py's pies were read right, and what was wrong: python3 score.py FOLDER READ."""
import json,sys,csv,os
D,O=sys.argv[1:3]; T=json.load(open(D+"/truth.json")); ok=na=nt=0; bad=[]
for k,t in T.items():
    try: rows=list(csv.reader(open(f"{O}/{k}.csv")))
    except OSError: bad.append((k,"not read",t["why"])); continue
    r=[(x[0],float(x[-1] or -1)) for x in rows[1:]]if rows[0][0]=="category" else [("",float(x[-1] or -1)) for x in rows[1:]]
    n=len(t["v"]); good=False
    if len(r)==n:
        for V,N in ((t["v"],t["names"]),(t["v"][::-1],t["names"][::-1])):
            for s in range(n):
                if all(abs(r[(j+s)%n][1]-V[j])<.7 for j in range(n)):
                    hit=sum(r[(j+s)%n][0].lower()==N[j].lower() for j in range(n))
                    if not good or hit>best[0]: best=(hit,[(N[j],r[(j+s)%n][0]) for j in range(n) if r[(j+s)%n][0].lower()!=N[j].lower()])
                    good=True
    if good:
        ok+=1; na+=best[0]; nt+=n
        if best[1]: bad.append((k,"names",best[1],t["why"]))
    else: bad.append((k,"values",[round(x[1],1) for x in r],[round(x,1) for x in t["v"]],t["why"]))
print(f"pies right {ok}/{len(T)}, names {na}/{nt}")
for b in bad: print(*b)
