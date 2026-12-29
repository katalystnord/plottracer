# score.py FOLDER READ [-v]: of the charts make.py drew in FOLDER, how many values are within 2% and 5% of the range.
# READ holds what `plottracer read FIGURE --to json --out READ/FIGURE.json` wrote of each.
import json,sys,os
from difflib import SequenceMatcher as M
T=json.load(open(sys.argv[1]+'/truth.json')); n=tot=ok2=ok5=got=whole=0; bad=[]
for f,t in sorted(T.items()):
    want=sum(map(len,t['series'].values())); tot+=want; p=f'{sys.argv[2]}/{f}.json'
    if not os.path.exists(p): bad.append((f,'not read')); continue
    n+=1; S=json.load(open(p)); S=S['series'] if isinstance(S,dict) else []; r=t['hi']-t['lo']; good=0; g=0
    for name,v in t['series'].items():
        s=max(S,key=lambda s:M(None,s['name'],name).ratio(),default=None) if len(t['series'])>1 else (S[0] if S else None)
        if not s: continue
        k=t['names']; pts={q.get('Name') or '':q['Value'] for q in s['points'] if q.get('Value') is not None}; order={q['Axis']:q['Value'] for q in s['points'] if q.get('Value') is not None}
        for i,(nm,x) in enumerate(zip(k,v)):
            best=max(pts,key=lambda a:M(None,a,nm).ratio(),default=None); y=pts[best] if best and M(None,best,nm).ratio()>.6 else order.get(i+1) if t['top'] else None
            if y is None: continue
            g+=1; e=abs(y-x)/r; ok2+=e<=.02; ok5+=e<=.05; good+=e<=.02
    got+=g; whole+=good==want
    if good<want: bad.append((f,t['kind'],'n',t['n'],'k',t['k'],'good',good,'read',g,'of',want))
print(n,'charts read of',len(T),'| all values within 2%:',whole,'| values',tot,'read',got,'within 2%',ok2,'within 5%',ok5)
if '-v' in sys.argv: [print(*b) for b in bad if b[1]!='not read']
