# make.py FOLDER SEED N : random spider charts with their truth (round ones as matplotlib draws them, and cornered ones as
# spreadsheets do). The figures beside this file are of `make.py FOLDER 1 120`: two is s001, raised s078, thin s048 and
# round s090; three is s052 of `make.py FOLDER 34 60` with n drawn from [3, 4] only, as are slanted
# (s026), halves (s037) and close (s059), whose truth is in numbers.json. score.py counts how well a whole folder is read.
import json,os,random,sys,math
import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt, numpy as np
O=sys.argv[1]; os.makedirs(O,exist_ok=True); random.seed(int(sys.argv[2])); T={}
W="Clarity Speed Strength Comfort Price Safety Range Weight Noise Color Aroma Sweetness Bitterness Acidity Texture Crispness Juiciness Hardness Stability Recall Precision Accuracy Latency Coverage Fairness Mobility Vision Hearing Breathing Sleeping Eating Speech Trust Support Teamwork Leadership".split()
P=["tab10","Dark2","Set1"]
for i in range(int(sys.argv[3])):
    n=random.choice([3,4,5,5,6,6,7,8,8,9,10,12,14]); names=random.sample(W,n); k=random.choice([1,2,2,3,4]); step=random.choice([1,2,5,10,20,25,.2,.1,.5]); m=random.randint(4,6); lo=random.choice([0,0,0,0,step*random.randint(1,3)]); hi=lo+m*step
    V=[[random.uniform(lo+.1*(hi-lo),hi) for _ in range(n)] for _ in range(k)]; S=["Control","Treated","Model A","Model B"][:k]
    dpi=random.choice([70,90,110,150]); cm=plt.get_cmap(random.choice(P)); kind=random.choice(["round","corner","corner"]); axes=random.random()<.6 or kind=="round"; fill=random.random()<.4; mk=random.choice([None,None,"o","s"]); lw=random.choice([1.2,2,2.5]); g=random.choice(["#d9d9d9","#bbbbbb","#888888"]); top=kind=="corner" or random.random()<.5; fs=random.choice([8,10,12])
    th=np.arange(n)*2*np.pi/n
    if kind=="round":
        fig=plt.figure(figsize=(8,5),dpi=dpi); ax=fig.add_subplot(polar=True)
        if top: ax.set_theta_offset(np.pi/2); ax.set_theta_direction(-1)
        for v,s,c in zip(V,S,range(k)):
            ax.plot(np.r_[th,0],np.r_[v,v[0]],color=cm(c),lw=lw,marker=mk,label=s)
            if fill: ax.fill(np.r_[th,0],np.r_[v,v[0]],color=cm(c),alpha=.2)
        ax.set_xticks(th); ax.set_xticklabels(names,fontsize=fs); ax.set_ylim(lo,hi); ax.set_yticks([lo+step*j for j in range(1,m+1)]); ax.tick_params(axis="y",labelsize=fs-1); ax.grid(color=g)
        pt=lambda t,v:ax.transData.transform((t,v)); c0=pt(0,lo); far=[pt(t,hi) for t in th]; sg=1
    else:
        fig,ax=plt.subplots(figsize=(8,5),dpi=dpi); ax.set_aspect("equal"); ax.axis("off"); a=np.pi/2-th; R=lambda v:(np.asarray(v)-lo)/(hi-lo)
        xy=lambda r:(np.r_[r*np.cos(a),(r*np.cos(a))[:1]],np.r_[r*np.sin(a),(r*np.sin(a))[:1]])
        for j in range(1,m+1): ax.plot(*xy(np.full(n,j/m)),color=g,lw=.8,zorder=1)
        if axes: [ax.plot([0,np.cos(q)],[0,np.sin(q)],color=g,lw=.8,zorder=1) for q in a]
        for v,s,c in zip(V,S,range(k)):
            ax.plot(*xy(R(v)),color=cm(c),lw=lw,marker=mk,label=s,zorder=3)
            if fill: ax.fill(*xy(R(v)),color=cm(c),alpha=.2,zorder=2)
        for j in range(m+1): ax.text(-.03,j/m,("%g"%round(lo+step*j,6)),ha="right",va="center",fontsize=fs-1,zorder=5)
        for q,s in zip(a,names): ax.text(1.08*np.cos(q),1.08*np.sin(q),s,ha="center" if abs(np.cos(q))<.2 else "left" if np.cos(q)>0 else "right",va="center" if abs(np.sin(q))<.9 else "bottom" if np.sin(q)>0 else "top",fontsize=fs)
        ax.set_xlim(-1.5,1.5); ax.set_ylim(-1.25,1.25); pt=lambda x,y:ax.transData.transform((x,y)); c0=pt(0,0); far=[pt(np.cos(q),np.sin(q)) for q in a]
    if k>1: ax.legend(loc="center left",bbox_to_anchor=(1.12,.95) if kind=="round" else (.98,.95),fontsize=8,frameon=random.random()<.5)
    if random.random()<.3: ax.set_title("Mean scores by group",pad=22)
    fig.subplots_adjust(left=.05,right=.8); fig.canvas.draw(); H=fig.bbox.height
    f=f"s{i:03}."+random.choice(["png","png","jpg"]); c0=pt(0,lo) if kind=="round" else pt(0,0); far=[pt(t,hi) for t in th] if kind=="round" else [pt(np.cos(q),np.sin(q)) for q in a]
    fig.savefig(f"{O}/{f}"); plt.close(fig)
    T[f]=dict(center=[c0[0],H-c0[1]],far=[[p[0],H-p[1]] for p in far],lo=lo,hi=hi,names=names,series=dict(zip(S,V)),kind=kind,axes=axes,n=n,k=k,fill=fill,dpi=dpi,top=top,step=step)
json.dump(T,open(O+"/truth.json","w"))
