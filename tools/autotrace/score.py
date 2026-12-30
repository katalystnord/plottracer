"""How well `plottracer read` does on published figures with nobody helping: python3 score.py PROGRAM FIGURES OUT [-v]

FIGURES is the unpacked CHART-Info 2022 PMC test set (for testing only, never for training); OUT keeps what was read, so
give each version a new folder. ONLY=box scores one kind. SET=2 takes 150 others, from papers that have
no figure in the first 150; SET=3 takes others again; SET=all takes every figure there is. The same 150 figures every time, 30 of each kind. A value counts as found within 2% of the
range of the data; whether an axis is logarithmic is read from the numbers at its ticks. The starting point, 3.4, is in ROADMAP.md under 3.8.
"""
import json,glob,random,re,os,sys,math,subprocess,collections,itertools
from concurrent.futures import ThreadPoolExecutor
A,C,S=os.path.abspath(sys.argv[1]),os.path.join(sys.argv[2],''),os.path.join(sys.argv[3],'')
os.makedirs(S,exist_ok=True)
def straight(P):   # how well a straight line goes through the pairs, 0 to 1
    n=len(P); mx=sum(a for a,_ in P)/n; my=sum(b for _,b in P)/n
    xx=sum((a-mx)**2 for a,_ in P); yy=sum((b-my)**2 for _,b in P)
    return sum((a-mx)*(b-my) for a,b in P)**2/(xx*yy) if xx*yy else 0
def log_axis(d,a):   # whether the axis is logarithmic, by the numbers at its ticks; None where they do not say
    if not d.get('task4'): return None
    T={b['id']:b['text'] for b in d['task2']['output']['text_blocks']}; P=[]
    for t in d['task4']['output']['axes'].get(a+'-axis') or []:
        try: P.append((t['tick_pt'],float(T[t['id']].replace('\u2212','-').replace(' ','').replace(',','').rstrip('%'))))
        except (KeyError,ValueError,TypeError): pass
    if len(P)<3: return None
    k=max('xy',key=lambda k:max(p[k] for p,_ in P)-min(p[k] for p,_ in P)); P=[(p[k],v) for p,v in P]
    if min(v for _,v in P)<=0: return False
    lin,log=straight(P),straight([(p,math.log10(v)) for p,v in P])
    return log>lin if max(lin,log)>.99 else None
by=collections.defaultdict(dict); LOG={}
for f in sorted(glob.glob(C+'final_full_GT/*/annotations_JSON/*.json')):
    d=json.load(open(f)); n=os.path.basename(f)[:-5]
    img=glob.glob(C+'chart_images/'+f.split('/')[-3]+'/images/'+glob.escape(n)+'.*')
    LOG[n]={a:log_axis(d,a) for a in 'xy'}
    if img: by[d['task1']['output']['chart_type']][n]=(img[0],d['task6']['output']['data series'])
ONLY=os.environ.get('ONLY'); r=random.Random(34); jobs=[]
first={t:r.sample(sorted(by[t]),30) for t in sorted(by)}; pick=first
if os.environ.get('SET')=='2':
    paper=lambda n:n.split('___')[0]; seen={paper(n) for v in first.values() for n in v}
    pick={t:r.sample([n for n in sorted(by[t]) if paper(n) not in seen],30) for t in sorted(by)}
if os.environ.get('SET')=='3':
    paper=lambda n:n.split('___')[0]; seen={paper(n) for v in first.values() for n in v}
    second={t:r.sample([n for n in sorted(by[t]) if paper(n) not in seen],30) for t in sorted(by)}; seen|={paper(n) for v in second.values() for n in v}
    pick={t:(lambda left:r.sample(left,min(30,len(left))))([n for n in sorted(by[t]) if paper(n) not in seen]) for t in sorted(by)}
if os.environ.get('SET')=='all': pick={t:sorted(by[t]) for t in by}
for t in sorted(by): jobs+=[(t,n)+by[t][n] for n in pick[t]]
if ONLY: jobs=[j for j in jobs if ONLY in j[0]]; by={t:by[t] for t in by if ONLY in t}
def run(j):
    t,n,img,_=j; out=S+n+'.json'
    if os.path.exists(S+n+'.log'): return
    try: p=subprocess.run([A,'read',img,'--to','json','--out',out,'--overwrite'],capture_output=True,text=True,timeout=100); s=p.stdout+p.stderr+f'\nexit {p.returncode}'
    except subprocess.TimeoutExpired: s='exit timeout'
    open(S+n+'.log','w').write(s)
with ThreadPoolExecutor(int(os.environ.get('AT_ONCE',4))) as e: list(e.map(run,jobs))
num=lambda v:isinstance(v,(int,float)) and not isinstance(v,bool)
def scale(vs,log=None):   # log: what the axis is, None to go by the values
    vs=[v for v in vs if num(v)]
    if not vs: return None
    if min(vs)>0 and (max(vs)/min(vs)>300 if log is None else log): return lambda v:math.log10(v) if v>0 else -99, (math.log10(max(vs))-math.log10(min(vs)))
    return (lambda v:v),(max(vs)-min(vs))
def pair(T,V):   # one to one, nearest first; coordinates already in shares of the range
    c=sorted((max(abs(a-b) for a,b in zip(t,v)),i,k) for i,t in enumerate(T) for k,v in enumerate(V) if all(abs(a-b)<=.02 for a,b in zip(t,v)))
    I,K=set(),set()
    for _,i,k in c:
        if i not in I and k not in K: I.add(i);K.add(k)
    return len(I)
def on_the_left(graphs,truth):   # the truth has every point on both value axes, y and y2: what was read on the right one, in values of the left one
    both=[(p['y2'],p['y']) for s in truth for p in s['data'] if num(p.get('y')) and num(p.get('y2'))]; out=[]
    lo,hi=(min(both),max(both)) if both else ((0,0),(1,1)); k=(hi[1]-lo[1])/((hi[0]-lo[0]) or 1)
    for i,g in enumerate(graphs):
        for s in g['data'].get('series') or []:
            out.append(s if i==0 else {**s,**{w:[{**p,**{y:lo[1]+k*(p[y]-lo[0]) for y in ('Y','Value') if num(p.get(y))}} for p in s[w]] for w in ('points','tuples') if w in s}})
    return out
def score(t,n,truth):
    log=open(S+n+'.log').read(); kind=next((l.split('read as ')[1].strip(' .') for l in log.splitlines() if 'read as ' in l and 'not recogn' not in l),None)
    if 'not read, as' in log: return 'axes not read',0,0,log
    if not os.path.exists(S+n+'.json'): return 'nothing written',0,0,log
    v=json.load(open(S+n+'.json')); ser=v.get('series') or on_the_left(v.get('graphs') or [],truth)
    if t=='vertical box':
        # every one of the five values to a box, within 2% of the range of them all
        low=lambda q:{re.sub('[^a-z0-9]','',k.lower()):x for k,x in q.items()}
        T=[[low(p).get(k) for k in ('min','firstquartile','median','thirdquartile','max')] for s in truth for p in s['data']]
        V=[[low(p).get(k) for k in ('whiskerlo','q1','median','q3','whiskerhi')] for s in ser for p in s.get('tuples',[])]
        al=[x for b in T for x in b if num(x)]
        if not al: return 'no truth',None,None,log
        f,w=scale(al,LOG[n]['y']); w=w or 1
        near=lambda b,c:sum(num(x) and num(y) and abs(f(x)-f(y))<=.02*w for x,y in zip(b,c))
        I,K,h=set(),set(),0
        for c,i,k in sorted(((near(b,c),i,k) for i,b in enumerate(T) for k,c in enumerate(V)),reverse=True):
            if i not in I and k not in K: I.add(i);K.add(k);h+=c
        return f'as {kind}',h/len(al),h/max(1,sum(num(x) for b in V for x in b)),log
    if 'bar' in t:
        T=[p['y'] for s in truth for p in s['data'] if num(p.get('y'))]
        V=[p['Value'] for s in ser for p in s.get('tuples',[]) if num(p.get('Value'))]
        if not T: return 'no truth',None,None,log
        if max(map(abs,T))<=1.1 and max(map(abs,V),default=0)>2.2: V=[v/100 for v in V]   # the truth has 26% as 0.26
        f,_=scale(T,LOG[n]['y']) ; w=max(map(abs,T)) if f(10)==10 else scale(T,LOG[n]['y'])[1]
        k=pair([(f(a)/w,) for a in T],[(f(a)/w,) for a in V]); return f'as {kind}',k/len(T),k/max(1,len(V)),log
    P=[(p.get('x'),p.get('y')) for s in truth for p in s['data']]
    if not all(num(x) for x,_ in P):
        names=[]
        for x,_ in P:
            if x not in names: names.append(x)
        fix=lambda x:names.index(x)+1
    else: fix=lambda x:x
    V=[[(p.get('X',p.get('position',p.get('Position'))),p.get('Y',p.get('Value'))) for p in s.get('points',s.get('tuples',[]))] for s in ser]
    V=[[p for p in s if num(p[0]) and num(p[1])] for s in V]
    TS=[[(fix(p['x']),p['y']) for p in s['data'] if num(p.get('y'))] for s in truth]
    al=[p for s in TS for p in s]
    if not al: return 'no truth',None,None,log
    fx,wx=scale([p[0] for p in al],LOG[n]['x']); fy,wy=scale([p[1] for p in al],LOG[n]['y']); wx=wx or 1; wy=wy or 1
    g=lambda s:[(fx(a)/wx,fy(b)/wy) for a,b in s]
    TS=[g(s) for s in TS]; V=[sorted(g(s)) for s in V]
    if t=='scatter':
        a=[p for s in TS for p in s]; b=[p for s in V for p in s]; k=pair(a,b) if len(a)*len(b)<4e7 else 0
        return f'as {kind}',k/len(a),k/max(1,len(b)),log
    def on(p,s):
        x,y=p
        near=[q for q in s if abs(q[0]-x)<=.02]
        if any(abs(q[1]-y)<=.02 for q in near): return True
        for a,b in zip(s,s[1:]):
            # as far from the line as from a point: straight up or down, a steep line is missed by a hair's breadth
            if a[0]-.02<=x<=b[0]+.02:
                dx,dy=b[0]-a[0],b[1]-a[1]; k=max(0,min(1,((x-a[0])*dx+(y-a[1])*dy)/(dx*dx+dy*dy or 1)))
                if math.hypot(a[0]+k*dx-x,a[1]+k*dy-y)<=.02: return True
        return False
    # each true line against one read line; and the reverse, what was read that is on some true line
    m=sorted(((sum(on(p,s) for p in ts),i,k) for i,ts in enumerate(TS) for k,s in enumerate(V)),reverse=True); I,K,h=set(),set(),0
    for c,i,k in m:
        if i not in I and k not in K: I.add(i);K.add(k);h+=c
    b=[p for s in V for p in s]; st=[sorted(s) for s in TS]; ok=sum(any(on(p,s) for s in st) for p in b)
    return f'as {kind}',h/len(al),ok/max(1,len(b)),log
if __name__=='__main__':
    for t in sorted(by):
        R=[(n,)+score(t,n,tr) for tt,n,_,tr in jobs if tt==t]; R=[r for r in R if r[2] is not None]
        q=lambda a,b:sum(r[2]>=a and r[3]>=b for r in R)
        print(f"{t}: {len(R)} figures; right (95% found, 90% true) {q(.95,.9)}; mostly (80/80) {q(.8,.8)}; half {q(.5,.5)}; mean found {sum(r[2] for r in R)/len(R):.2f}", dict(collections.Counter(r[1] for r in R)))
        if '-v' in sys.argv:
            for r in R: print('   ',r[0],r[1],f'{r[2]:.2f} {r[3]:.2f}')
