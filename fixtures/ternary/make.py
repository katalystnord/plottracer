# make.py FOLDER SEED N : random ternary diagrams with their truth, in the styles published ones have: names at the corners or
# along the sides, numbers either way round, 0 to 1 or 0 to 100, with or without a grid, filled or not.
import json,math,os,random,sys
import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt
O=sys.argv[1]; os.makedirs(O,exist_ok=True); random.seed(int(sys.argv[2])); T={}
W="Clay Sand Silt Quartz Carbonate Water Ethanol Toluene Chitosan Alginate Cellulose Turnover Nestedness Similarity Feldspar Lithics Starch Glycerol Protein Lipid Acetone Hexane".split()
H=math.sqrt(3)/2
for i in range(int(sys.argv[3])):
    names=random.sample(W,3); hundred=random.random()<.6; k=random.choice([4,5,5,10]); grid=random.choice([None,"-","--",":"]); g=random.choice(["#bbbbbb","#888888","#d0d0d0"])
    numbers=random.random()<.8; round_=random.choice([1,-1]); at=random.choice(["corners","corners","sides"]) if numbers else "corners"
    edge=random.choice(["black","black","black","#444444"]); lw=random.choice([.8,1,1.5,2]); fill=random.choice([None,None,None,"#e6f2dc","#fdf3dd"]); dpi=random.choice([70,100,150]); fs=random.choice([9,11,13])
    fig,ax=plt.subplots(figsize=(6.4,5.6),dpi=dpi); ax.set_aspect("equal"); ax.axis("off"); ax.set_xlim(-.25,1.25); ax.set_ylim(-.24,1.1)
    P=[(0,0),(1,0),(.5,H)]; mix=lambda s:(sum(q*p[0] for q,p in zip(s,P)),sum(q*p[1] for q,p in zip(s,P)))
    if fill: ax.fill(*zip(*P),color=fill,zorder=0)
    ax.plot(*zip(*(P+P[:1])),color=edge,lw=lw,zorder=3)
    for j in range(1,k):
        t=j/k
        for c in range(3):
            a,b=(c+1)%3,(c+2)%3; u=[0]*3; v=[0]*3; u[c]=v[c]=t; u[a]=1-t; v[b]=1-t
            if grid: ax.plot(*zip(mix(u),mix(v)),color=g,lw=.7,ls=grid,zorder=1)
            if numbers:   # the numbers of c along the side from its neighbour to it
                s=u if round_>0 else v; x,y=mix(s); o=[(0,-.05),(.06,.01),(-.06,.01)][{frozenset((0,1)):0,frozenset((1,2)):1,frozenset((0,2)):2}[frozenset((c,a if round_>0 else b))]]
                ax.text(x+o[0],y+o[1],("%g"%round(100*t)) if hundred else "%.*f"%(1 if k in(5,10) else 2,t),ha="center",va="center",fontsize=fs-2)
    if at=="corners":
        for n,(x,y),(dx,dy) in zip(names,P,[(-.03,-.08),(.03,-.08),(0,.05)]): ax.text(x+dx,y+dy,n,ha="center",va="center",fontsize=fs)
    else:
        for c in range(3):
            o=c; a=(c+1)%3 if round_>0 else (c+2)%3; s=[0]*3; s[o]=.5; s[a]=.5; x,y=mix(s); side=frozenset((o,a))
            dx,dy,r={frozenset((0,1)):(0,-.13,0),frozenset((1,2)):(.15,.08,-60),frozenset((0,2)):(-.15,.08,60)}[side]
            ax.text(x+dx,y+dy,names[c]+random.choice([""," (%)"] if hundred else [""]),ha="center",va="center",rotation=r,fontsize=fs)
    ns=random.choice([1,1,2,3]); mk=random.sample(["o","s","^","D"],ns); cl=random.sample(["#d62728","#1f77b4","#2ca02c","#9467bd","#ff7f0e"],ns); S={}
    for n,m,c in zip(["Series A","Series B","Series C"],mk,cl):
        pts=[]
        for _ in range(random.randint(5,18)):
            q=[-math.log(random.random()) for _ in P]; q=[z/sum(q) for z in q]; pts.append(q)
        ax.plot(*zip(*map(mix,pts)),m,color=c,ms=random.choice([4,6]),zorder=5,label=n); S[n]=pts
    if ns>1: ax.legend(loc="upper right",fontsize=8)
    fig.canvas.draw(); h=fig.bbox.height; px=[ax.transData.transform(p) for p in P]; f=f"t{i:03}."+random.choice(["png","png","jpg"]); fig.savefig(f"{O}/{f}"); plt.close(fig)
    T[f]=dict(corners=[[p[0],h-p[1]] for p in px],names=names,hundred=hundred,numbers=numbers,round=round_,at=at,grid=grid,series=S)
json.dump(T,open(O+"/truth.json","w"))
