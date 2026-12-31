"""Scores the charts of draw_bars.py once read: score_bars.py FOLDER [-v]. Values, names and series apart."""
import json,glob,sys,os,collections
D=sys.argv[1]; R=collections.defaultdict(list)
for t in sorted(glob.glob(D+'/*.truth')):
    n=os.path.basename(t)[:-6]; T=json.load(open(t)); case=n.rsplit('-',1)[0]; log=open(t[:-6]+'.log').read(); j=t[:-6]+'.json'
    ser=[]
    if os.path.exists(j): d=json.load(open(j)); ser=d.get('series') or [s for g in d.get('graphs',[]) for s in g['data'].get('series',[])]
    kind=next((l.split('read as ')[1] for l in log.splitlines() if 'read as ' in l),'?')
    allv=[abs(v) for s in T['values'] for v in s]; top=max(sum(abs(s[i]) for s in T['values']) for i in range(len(T['names']))) if T['stacked'] else max(allv)
    near=lambda a,b:a is not None and (abs(a-b)<=.05*abs(b) if T['log'] else abs(a-b)<=.015*top)
    got=[[(p.get('category') or '',p.get('Value')) for p in s.get('tuples',[])] for s in ser]
    H=case in('horizontal','stacked_h')
    if H: T['names'].reverse(); [v.reverse() for v in T['values']]
    if case=='each_color': got=[sorted((p for g in got for p in g),key=lambda p:T['names'].index(p[0]) if p[0] in T['names'] else 99)]
    total=len(allv); used=set(); val=nam=sname=0
    for k,s in enumerate(T['values']):   # the read series that fits this one best, bar by bar in order
        def fit(g): return sum(near(g[i][1],v) for i,v in enumerate(s) if i<len(g))
        c=sorted(((fit(g),q) for q,g in enumerate(got) if q not in used),reverse=True)
        if not c: continue
        h,q=c[0]; used.add(q); val+=h; nam+=sum(got[q][i][0].replace(' ','')==T['names'][i].replace(' ','') for i in range(min(len(got[q]),len(s))))
        sname+=ser[q].get('name')==T['series'][k]
    # values anywhere, whatever order: tells a wrong place from a wrong value
    pool=[p[1] for g in got for p in g]; anyw=0
    for s in T['values']:
        for v in s:
            m=next((x for x in pool if near(x,v)),None)
            if m is not None: pool.remove(m); anyw+=1
    R[case].append((n,val/total,anyw/total,nam/total,sname/len(T['series']) if len(T['series'])>1 else None,sum(map(len,got)),total,kind,[l.strip() for l in log.splitlines() if 'read as' not in l and l.strip() and not l.strip().startswith(('Male','Female','Placebo','Drug','2019','2020')) and '.json' not in l]))
full=0
print('case             right of n | values  anywhere names  series')
for c,rs in sorted(R.items(),key=lambda x:sum(r[1] for r in x[1])/len(x[1])):
    m=lambda i:sum(r[i] for r in rs if r[i] is not None)/max(1,sum(r[i] is not None for r in rs)); ok=sum(r[1]==1 and r[5]==r[6] for r in rs); full+=ok
    print(f"{c:16} {ok} of {len(rs)} | {m(1):.2f} {m(2):.2f} {m(3):.2f} {m(4) if rs[0][4] is not None else '-'}")
    if '-v' in sys.argv:
        for r in rs:
            if r[1]<1 or r[3]<1 or r[5]!=r[6]: print('     ',r[0],f'val {r[1]:.2f} name {r[3]:.2f} bars {r[5]}/{r[6]} {r[7]}',' | '.join(r[8])[:230])
print(full,'of',sum(map(len,R.values())))
