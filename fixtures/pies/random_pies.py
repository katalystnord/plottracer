"""Pies drawn at random, to measure with: python3 random_pies.py FOLDER SEED HOW_MANY; then plottracer read FOLDER/r* --type pie --to csv --out READ, and score.py FOLDER READ."""
import json,os,random,sys
import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt
O=sys.argv[1]; os.makedirs(O,exist_ok=True); random.seed(int(sys.argv[2])); truth={}
W="Clay Silt Sand Gravel Peat Loam Chalk Basalt Granite Shale Marl Quartz Mica Iron Copper Zinc Lead Tin Nickel Cobalt Urban Forest Grassland Cropland Wetland Water Other Unknown Protein Lipid Starch Fiber Sugar Ash".split()
P=["tab10","Set2","Pastel1","viridis","Blues","Set3","Dark2","tab20c"]
for i in range(int(sys.argv[3])):
    n=random.randint(2,10); v=[random.uniform(.5,10) for _ in range(n)]; t=sum(v); v=[100*x/t for x in v]; names=random.sample(W,n)
    if random.random()<.25: names=[a+" "+b.lower() for a,b in zip(names,random.sample(W,n))]
    cm=plt.get_cmap(random.choice(P)); c=[cm(k) if cm.N<30 else cm((k+.5)/n) for k in range(n)]
    leg=random.random()<.4; wp={}
    if random.random()<.5: wp=dict(edgecolor=random.choice(["white","black"]),linewidth=random.choice([.5,1,2]))
    donut=random.random()<.3
    if donut: wp["width"]=random.uniform(.25,.6)
    ex=[0]*n
    if n>3 and random.random()<.2: ex[random.randrange(n)]=random.choice([.05,.1,.2])
    pct=random.random()<.6; dpi=random.choice([60,80,100,150,200])
    fig,ax=plt.subplots(figsize=(6,4.5),dpi=dpi)
    g=ax.pie(v,labels=None if leg else names,colors=c,startangle=random.choice([0,90,random.uniform(0,360)]),counterclock=random.random()<.5,explode=ex,autopct="%1.1f%%" if pct else None,pctdistance=.6 if not donut else 1-wp["width"]/2,wedgeprops=wp,shadow=random.random()<.05,textprops=dict(fontsize=random.choice([7,9,11])))
    if leg: ax.legend(g[0],names,loc="center left",bbox_to_anchor=(1,.5),frameon=random.random()<.5,fontsize=8)
    if random.random()<.4: ax.set_title("Share of the "+random.choice(W).lower())
    ext=random.choice(["png","png","jpg"]); fig.savefig(f"{O}/r{i:03}.{ext}",bbox_inches="tight" if leg else None); plt.close(fig); truth[f"r{i:03}"]=dict(v=v,names=names,why=dict(n=n,leg=leg,donut=wp.get("width"),ex=max(ex),dpi=dpi,cm=cm.name,edge=wp.get("edgecolor"),lw=wp.get("linewidth"),pct=pct,ext=ext))
json.dump(truth,open(O+"/truth.json","w"))
